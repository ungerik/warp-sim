//! `warp-sim`: native command-line renderer over `oracle` and `render`.
//!
//! ```text
//! warp-sim render <scene.json> [-o out.png] [--probes out.probes.json]
//!                 [--tile-size 32] [--checkpoint-dir DIR] [--threads N]
//!                 [--no-resume] [--oracle-only]
//! warp-sim validate <scene.json>
//! ```
//!
//! With a GPU adapter (and without `--oracle-only`), `render` first renders
//! the GPU column, the f32 renderer at the step tolerance the pixel size
//! calls for (`diff::tolerance`, recorded in the GPU probe dump), and writes
//! it after the oracle outputs as `<stem>.gpu.png` and
//! `<stem>.gpu.probes.json`; a missing or failing GPU is reported, the
//! oracle renders alone, and a GPU column an earlier run left beside the
//! PNG is removed. Up to 64 Mpx; software adapters only with
//! `WARP_SIM_SOFTWARE_GPU=1`.
//!
//! A scene with a desert environment (Showcase Demo 6) reads its terrain
//! assets from `assets/<hash>.png` beside the scene file, in `validate` and
//! `render`; a missing asset, or one that does not hash to its name, is an
//! invalid scene.
//!
//! Exit codes: 0 success; 1 runtime or I/O failure; 2 invalid scene (every
//! issue on stderr with its path); 64 usage error.
//!
//! Environment: `WARP_SIM_NO_ADAPTER=1` behaves as if there were no GPU
//! adapter; `WARP_SIM_SOFTWARE_GPU=1` renders the GPU column on a software
//! adapter too; `WARP_SIM_TEST_ABORT_AFTER_TILES=N` exits 1 after N tiles
//! were checkpointed (simulates a kill, for the resume tests).

mod adapter;
mod checkpoint;
mod error;
mod files;
mod job;
mod output;
mod pipeline;
mod render_cmd;
mod report;
#[cfg(test)]
mod test_support;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{Parser, Subcommand};

use crate::error::{CliError, EXIT_OK, EXIT_USAGE};
use crate::render_cmd::{Env, RenderArgs};
use crate::report::Reporter;

/// Curved-spacetime renderer: CPU oracle stills, and GPU stills to compare
/// them with, from scene files.
#[derive(Parser, Debug)]
#[command(name = "warp-sim", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Render a still with the CPU oracle (PNG, probe-ray dump, resumable
    /// tile checkpoints) and, with a GPU adapter, the GPU column next to it.
    Render(RenderArgs),
    /// Validate a scene file (the same checks `render` runs before tracing)
    /// and print its revision id.
    Validate {
        /// Scene file (JSON, schema_version 1).
        scene: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            let code = match err.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => EXIT_OK,
                _ => EXIT_USAGE,
            };
            let _ = err.print();
            return ExitCode::from(code);
        }
    };
    let reporter = Reporter::stderr();
    let result = match &cli.command {
        Command::Render(args) => {
            Env::from_process().and_then(|env| render_cmd::run(args, &env, &reporter))
        }
        Command::Validate { scene } => validate(scene),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            reporter.line(&err);
            ExitCode::from(err.exit_code())
        }
    }
}

/// Prints the scene's revision id on stdout after running every check
/// `render` runs before tracing: the scene validator and the oracle's job
/// construction, so `validate` never accepts a scene `render` rejects.
fn validate(path: &Path) -> Result<(), CliError> {
    let id = job::load(path, job::oracle_job)?.revision;
    // A closed stdout (`warp-sim validate s.json | true`) is a runtime
    // error, not a panic.
    writeln!(std::io::stdout().lock(), "{id}")
        .map_err(|err| CliError::runtime("writing the revision id to stdout", err))
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn cli_definition_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn render_flags_parse() {
        let cli = Cli::try_parse_from([
            "warp-sim",
            "render",
            "s.json",
            "-o",
            "o.png",
            "--probes",
            "p.json",
            "--tile-size",
            "16",
            "--checkpoint-dir",
            "ck",
            "--threads",
            "3",
            "--no-resume",
            "--oracle-only",
        ])
        .unwrap();
        let Command::Render(args) = cli.command else {
            panic!("expected render");
        };
        assert_eq!(args.scene, PathBuf::from("s.json"));
        assert_eq!(args.output, Some(PathBuf::from("o.png")));
        assert_eq!(args.probes, Some(PathBuf::from("p.json")));
        assert_eq!(args.tile_size, 16);
        assert_eq!(args.checkpoint_dir, Some(PathBuf::from("ck")));
        assert_eq!(args.threads, Some(3));
        assert!(args.no_resume && args.oracle_only);
    }

    #[test]
    fn render_defaults() {
        let cli = Cli::try_parse_from(["warp-sim", "render", "s.json"]).unwrap();
        let Command::Render(args) = cli.command else {
            panic!("expected render");
        };
        assert_eq!(args.tile_size, 32);
        assert_eq!(args.threads, None);
        assert!(!args.no_resume && !args.oracle_only);
    }

    #[test]
    fn zero_sizes_are_usage_errors() {
        for flag in ["--tile-size", "--threads"] {
            let err = Cli::try_parse_from(["warp-sim", "render", "s.json", flag, "0"]).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::ValueValidation);
        }
        // Tiles below 8 pixels are refused; 8 is the smallest accepted.
        let parse =
            |size| Cli::try_parse_from(["warp-sim", "render", "s.json", "--tile-size", size]);
        assert_eq!(parse("7").unwrap_err().kind(), ErrorKind::ValueValidation);
        assert!(parse("8").is_ok());
    }
}
