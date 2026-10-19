//! Scene errors: every problem found, each with its path.

use std::fmt;

/// The path of the document itself, used for problems not inside a field.
pub const ROOT_PATH: &str = "(root)";

/// One problem with a scene file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// Where the problem is, like `camera.vertical_fov_deg` or
    /// `entities[0] (bh).mass` (the entity's `id` in parentheses when it has
    /// one); [`ROOT_PATH`] for the document as a whole.
    pub path: String,
    /// The failing constraint, with the offending value where it helps.
    pub message: String,
}

impl Issue {
    pub(crate) fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Issue {
    /// `path: message`, with control characters and the invisible
    /// characters that reorder or break lines (which a scene file can carry
    /// in ids and keys) escaped so they never reach a terminal or the editor
    /// raw.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_escaped(f, &self.path)?;
        f.write_str(": ")?;
        write_escaped(f, &self.message)
    }
}

fn write_escaped(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    // Bidirectional marks, embeddings, overrides and isolates (the
    // "Trojan Source" characters) and the Unicode line and paragraph
    // separators, besides the C0/C1 control characters.
    let invisible = |c: char| {
        matches!(
            c,
            '\u{061C}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
        )
    };
    for c in text.chars() {
        if c.is_control() || invisible(c) {
            write!(f, "{}", c.escape_default())?;
        } else {
            write!(f, "{c}")?;
        }
    }
    Ok(())
}

/// Why a scene was rejected. Holds every issue found (parse errors in each
/// top-level block and entity, then every failing validation rule), never
/// just the first. Displays one issue per line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneError {
    issues: Vec<Issue>,
}

impl SceneError {
    /// Wraps a non-empty list of issues.
    pub(crate) fn new(issues: Vec<Issue>) -> Self {
        debug_assert!(!issues.is_empty(), "a SceneError needs at least one issue");
        Self { issues }
    }

    /// The issues, in the order they were found.
    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, issue) in self.issues.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{issue}")?;
        }
        Ok(())
    }
}

impl std::error::Error for SceneError {}
