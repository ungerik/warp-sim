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
    /// `path: message`, with control and invisible characters (which a scene
    /// file can carry in ids and keys) escaped, see [`Escaped`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", Escaped(&self.path), Escaped(&self.message))
    }
}

/// Displays text with every control character (Unicode Cc) and every
/// invisible format or separator character (Cf, Zl, Zp: the bidirectional
/// "Trojan Source" controls, zero-width characters, the byte order mark, tag
/// characters) written as its `\u{…}` escape, so text that came from a scene
/// file never reaches a terminal or the editor raw.
pub struct Escaped<'a>(pub &'a str);

impl fmt::Display for Escaped<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for c in self.0.chars() {
            if c.is_control() || is_invisible(c) {
                write!(f, "{}", c.escape_default())?;
            } else {
                write!(f, "{c}")?;
            }
        }
        Ok(())
    }
}

/// Unicode general categories Cf, Zl and Zp (Unicode 17.0).
const INVISIBLE: [(char, char); 21] = [
    ('\u{00AD}', '\u{00AD}'),
    ('\u{0600}', '\u{0605}'),
    ('\u{061C}', '\u{061C}'),
    ('\u{06DD}', '\u{06DD}'),
    ('\u{070F}', '\u{070F}'),
    ('\u{0890}', '\u{0891}'),
    ('\u{08E2}', '\u{08E2}'),
    ('\u{180E}', '\u{180E}'),
    ('\u{200B}', '\u{200F}'),
    ('\u{2028}', '\u{202E}'),
    ('\u{2060}', '\u{2064}'),
    ('\u{2066}', '\u{206F}'),
    ('\u{FEFF}', '\u{FEFF}'),
    ('\u{FFF9}', '\u{FFFB}'),
    ('\u{110BD}', '\u{110BD}'),
    ('\u{110CD}', '\u{110CD}'),
    ('\u{13430}', '\u{1343F}'),
    ('\u{1BCA0}', '\u{1BCA3}'),
    ('\u{1D173}', '\u{1D17A}'),
    ('\u{E0001}', '\u{E0001}'),
    ('\u{E0020}', '\u{E007F}'),
];

fn is_invisible(c: char) -> bool {
    INVISIBLE.iter().any(|&(lo, hi)| (lo..=hi).contains(&c))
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
