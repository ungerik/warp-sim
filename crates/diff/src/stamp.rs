//! The evidence fingerprint (decisions D14, D18): the git tree hashes of the
//! crates and fixtures that produce a figure plus `Cargo.lock`, so a
//! committed figure can be checked against the code it claims to come from.

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

/// The inputs of every GPU and oracle figure: the render crates, the metric
/// compiler that generates `metric`'s Rust and WGSL kernels, the scene schema
/// the page's scene files parse under, the referee fixtures and the dependency
/// lock.
pub const FINGERPRINT_PATHS: [&str; 10] = [
    "crates/metric-compiler",
    "crates/metric",
    "crates/geodesic",
    "crates/oracle",
    "crates/render",
    "crates/diff",
    "crates/scene",
    "fixtures/gyoto",
    "fixtures/bruneton",
    "Cargo.lock",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    // Untracked files count whatever status.showUntrackedFiles says.
    let mut status = vec!["status", "--porcelain", "--untracked-files=all", "--"];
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
        // A source tarball has no git metadata; nothing to check there. In a
        // checkout every fingerprinted path must exist at HEAD.
        if !repo.join(".git").exists() {
            return;
        }
        let f = fingerprint(&repo).expect("every fingerprinted path exists at HEAD");
        assert_eq!(f.commit.len(), 40);
        assert_eq!(f.trees.len(), FINGERPRINT_PATHS.len());
        assert!(f.trees.iter().all(|(_, hash)| hash.len() == 40));
    }

    /// A scratch repository, removed when dropped.
    struct Scratch(std::path::PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Scratch {
        fn git(&self, args: &[&str]) {
            let out = Command::new("git")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .arg("-C")
                .arg(&self.0)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args([
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=/dev/null",
                ])
                .args(args)
                .output()
                .expect("git runs");
            assert!(out.status.success(), "git {args:?}: {out:?}");
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn commit(&self) {
            self.git(&["add", "-A"]);
            self.git(&["commit", "-q", "--no-verify", "-m", "c"]);
        }
    }

    // Value: protects=the D18 stamp on the evidence page: one tree hash per fingerprinted path at HEAD, and "plus uncommitted changes" exactly when a fingerprinted path has uncommitted or untracked changes; fails_when=the trees are taken from HEAD instead of HEAD:path, or dirty ignores untracked files, is always false, or watches the whole repository (regenerating the page dirties docs/ every time); why_new=the existing test checks only hash lengths in this repository and never dirty; seam=none; no_claim=a repository without git or without a commit
    #[test]
    fn fingerprint_follows_only_the_fingerprinted_paths() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let repo = Scratch(
            std::env::temp_dir().join(format!("warp-sim-stamp-{}-{nanos}", std::process::id())),
        );
        std::fs::create_dir_all(&repo.0).unwrap();
        repo.git(&["init", "-q"]);
        for path in FINGERPRINT_PATHS {
            let file = if path.ends_with(".lock") {
                path.to_owned()
            } else {
                format!("{path}/lib.rs")
            };
            repo.write(&file, path);
        }
        repo.write("docs/page.md", "page");
        repo.commit();
        let first = fingerprint(&repo.0).expect("fingerprint");
        assert!(!first.dirty);
        let paths: Vec<&str> = first.trees.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(paths, FINGERPRINT_PATHS);
        let mut hashes: Vec<&str> = first.trees.iter().map(|(_, h)| h.as_str()).collect();
        hashes.sort();
        hashes.dedup();
        assert_eq!(hashes.len(), FINGERPRINT_PATHS.len(), "one object per path");

        // Changes outside the fingerprinted paths leave the evidence clean.
        repo.write("docs/page.md", "regenerated page");
        repo.write("docs/new.png", "image");
        assert_eq!(fingerprint(&repo.0).expect("fingerprint"), first);

        // An edit or a new file inside them makes it dirty, not the trees.
        repo.write("crates/render/lib.rs", "edited");
        let edited = fingerprint(&repo.0).expect("fingerprint");
        assert!(edited.dirty);
        assert_eq!(edited.trees, first.trees);
        repo.commit();
        // Hidden untracked files still count.
        repo.git(&["config", "status.showUntrackedFiles", "no"]);
        repo.write("crates/diff/new.rs", "untracked");
        assert!(fingerprint(&repo.0).expect("fingerprint").dirty);
        repo.commit();

        // Committed, only the edited paths get new trees.
        let second = fingerprint(&repo.0).expect("fingerprint");
        assert!(!second.dirty);
        assert_ne!(second.commit, first.commit);
        for ((path, before), (_, after)) in first.trees.iter().zip(&second.trees) {
            let edited = path == "crates/render" || path == "crates/diff";
            assert_eq!(before != after, edited, "{path}");
        }
    }
}
