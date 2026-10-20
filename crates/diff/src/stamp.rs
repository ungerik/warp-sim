//! The evidence fingerprint (decisions D14, D18): the git tree hashes of the
//! crates that produce a figure plus `Cargo.lock`, so a committed figure can
//! be checked against the code it claims to come from.

use std::path::Path;
use std::process::Command;

use serde::Serialize;

/// The inputs of every GPU and oracle figure.
pub const FINGERPRINT_PATHS: [&str; 6] = [
    "crates/metric",
    "crates/geodesic",
    "crates/oracle",
    "crates/render",
    "crates/diff",
    "Cargo.lock",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fingerprint {
    /// HEAD when the evidence was generated.
    pub commit: String,
    /// (path, git object hash at HEAD) for each of [`FINGERPRINT_PATHS`].
    pub trees: Vec<(String, String)>,
    /// Whether any fingerprinted path had uncommitted changes, in which case
    /// the evidence does not belong to `commit` exactly.
    pub dirty: bool,
}

fn git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|err| format!("running git: {err}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// The fingerprint of the repository at `repo`.
pub fn fingerprint(repo: &Path) -> Result<Fingerprint, String> {
    let commit = git(repo, &["rev-parse", "HEAD"])?;
    let mut trees = Vec::new();
    for path in FINGERPRINT_PATHS {
        trees.push((
            path.to_owned(),
            git(repo, &["rev-parse", &format!("HEAD:{path}")])?,
        ));
    }
    let mut status = vec!["status", "--porcelain", "--"];
    status.extend(FINGERPRINT_PATHS);
    let dirty = !git(repo, &status)?.is_empty();
    Ok(Fingerprint {
        commit,
        trees,
        dirty,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_of_this_repository() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        // A source tarball has no git metadata; nothing to check there.
        let Ok(f) = fingerprint(&repo) else { return };
        assert_eq!(f.commit.len(), 40);
        assert_eq!(f.trees.len(), FINGERPRINT_PATHS.len());
        assert!(f.trees.iter().all(|(_, hash)| hash.len() == 40));
    }
}
