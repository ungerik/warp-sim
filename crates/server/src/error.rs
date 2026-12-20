//! Typed error model for [`crate::Engine`] and the MCP server.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

/// Errors returned by [`crate::Engine`], preserving exact CLI exit-code
/// semantics (`InvalidScene` -> exit 2, `Usage` -> exit 64,
/// `Io`/`Runtime`/`NoGpuAdapter`/`GpuUnavailable` -> exit 1).
#[derive(Debug, Error)]
pub enum EngineError {
    /// A scene failed parsing, schema validation, terrain asset verification,
    /// or oracle/GPU job construction. Carries per-entity [`scene::Issue`]s.
    #[error("{}", format_invalid_scene(.file, .issues))]
    InvalidScene {
        file: PathBuf,
        issues: Vec<scene::Issue>,
    },
    /// Invalid caller arguments (bad patch path, unknown preset, bad field
    /// name, non-finite parameter, etc.).
    #[error("{0}")]
    Usage(String),
    /// No usable GPU adapter was found.
    #[error("no GPU adapter")]
    NoGpuAdapter,
    /// A GPU adapter exists or was opened, but could not be used.
    #[error("{0}")]
    GpuUnavailable(String),
    /// File system I/O failure.
    #[error("{action} {}: {detail}", path.display())]
    Io {
        action: &'static str,
        path: PathBuf,
        detail: String,
    },
    /// Other runtime / encoding / rendering failure.
    #[error("{0}")]
    Runtime(String),
}

impl EngineError {
    pub fn io(action: &'static str, path: &Path, err: impl fmt::Display) -> Self {
        Self::Io {
            action,
            path: path.to_owned(),
            detail: err.to_string(),
        }
    }

    pub fn invalid_scene_root(file: impl Into<PathBuf>, message: impl Into<String>) -> Self {
        Self::InvalidScene {
            file: file.into(),
            issues: vec![scene::Issue {
                path: scene::ROOT_PATH.to_owned(),
                message: message.into(),
            }],
        }
    }
}

fn format_invalid_scene(file: &Path, issues: &[scene::Issue]) -> String {
    let mut out = format!(
        "{}: invalid scene ({} issue(s)):",
        file.display(),
        issues.len()
    );
    for issue in issues {
        out.push_str(&format!("\n  {}: {}", issue.path, issue.message));
    }
    out
}

impl From<io::Error> for EngineError {
    fn from(err: io::Error) -> Self {
        Self::Runtime(err.to_string())
    }
}
