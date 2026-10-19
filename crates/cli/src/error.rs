//! Command errors and their exit codes.

use std::fmt;
use std::path::{Path, PathBuf};

/// Exit code of a successful command.
pub const EXIT_OK: u8 = 0;
/// Exit code of a runtime or I/O failure (including the test abort hook).
pub const EXIT_RUNTIME: u8 = 1;
/// Exit code of a scene file that does not parse or validate.
pub const EXIT_INVALID_SCENE: u8 = 2;
/// Exit code of a command-line usage error (sysexits `EX_USAGE`).
pub const EXIT_USAGE: u8 = 64;

/// Why a command failed.
#[derive(Debug, thiserror::Error)]
pub enum CliError {
    /// The scene file was rejected; every issue carries its path.
    #[error("warp-sim: invalid scene {}:{}", crate::report::shown(.file), issue_lines(.issues))]
    InvalidScene {
        file: PathBuf,
        issues: Vec<scene::Issue>,
    },
    /// A bad combination of arguments or test-hook value found after
    /// parsing (clap reports the rest itself).
    #[error("warp-sim: {0}")]
    Usage(String),
    /// I/O or another runtime failure.
    #[error("warp-sim: {0}")]
    Runtime(String),
    /// `WARP_SIM_TEST_ABORT_AFTER_TILES` stopped the render (simulated kill).
    #[error(
        "warp-sim: aborted after {checkpointed} checkpointed tiles (WARP_SIM_TEST_ABORT_AFTER_TILES)"
    )]
    Aborted { checkpointed: usize },
}

/// One indented line per issue.
fn issue_lines(issues: &[scene::Issue]) -> String {
    issues.iter().map(|issue| format!("\n  {issue}")).collect()
}

impl CliError {
    pub fn runtime(context: impl fmt::Display, err: impl fmt::Display) -> Self {
        Self::Runtime(format!("{context}: {err}"))
    }

    /// A failed file operation: `<doing> <path>: <err>`.
    pub fn io(doing: &str, path: &Path, err: impl fmt::Display) -> Self {
        Self::runtime(format_args!("{doing} {}", crate::report::shown(path)), err)
    }

    pub fn exit_code(&self) -> u8 {
        match self {
            Self::InvalidScene { .. } => EXIT_INVALID_SCENE,
            Self::Usage(_) => EXIT_USAGE,
            Self::Runtime(_) | Self::Aborted { .. } => EXIT_RUNTIME,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes() {
        let invalid = CliError::InvalidScene {
            file: "s.json".into(),
            issues: vec![],
        };
        assert_eq!(invalid.exit_code(), EXIT_INVALID_SCENE);
        assert_eq!(CliError::Usage("x".into()).exit_code(), EXIT_USAGE);
        assert_eq!(CliError::Runtime("x".into()).exit_code(), EXIT_RUNTIME);
        assert_eq!(
            CliError::Aborted { checkpointed: 3 }.exit_code(),
            EXIT_RUNTIME
        );
    }

    #[test]
    fn invalid_scene_lists_every_issue_with_its_path() {
        let err = CliError::InvalidScene {
            file: "bad.json".into(),
            issues: vec![
                scene::Issue {
                    path: "entities[0] (bh).mass".into(),
                    message: "must be finite and > 0, got -1.0".into(),
                },
                scene::Issue {
                    path: "camera.width".into(),
                    message: "must be in 1..=16384 pixels, got 0".into(),
                },
            ],
        };
        assert_eq!(
            err.to_string(),
            "warp-sim: invalid scene bad.json:\n  entities[0] (bh).mass: must be finite and > 0, got -1.0\n  camera.width: must be in 1..=16384 pixels, got 0"
        );
    }
}
