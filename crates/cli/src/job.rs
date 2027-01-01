//! Scene file to oracle job: reading and validating a scene file, and the
//! hash that ties checkpointed tiles to the inputs and the build. The
//! mapping of scene fields onto the oracle's and the GPU's inputs is
//! `diff::columns`, shared with the evidence page.

use std::path::Path;

pub use diff::columns::{JobInputs, chosen_gpu_job, gpu_record, inputs, oracle_job};
use scene::RevisionId;
use server::io_util::read_sky_image;

use crate::agent_cmd::map_engine_err;
use crate::error::CliError;
use crate::files;

/// A scene file after every check that runs before tracing.
pub struct Loaded<S> {
    pub revision: RevisionId,
    pub inputs: JobInputs,
    pub source: S,
}

/// Reads and validates the scene file at `path`, loads the terrain assets
/// its environment names and the picture its sky names from `assets/`
/// beside it, and builds its tile source with `build`: the checks `validate` and `render` share, so
/// `validate` never accepts a scene `render` rejects. Every rejection, a
/// missing or wrong asset included, is an invalid scene (exit 2) naming the
/// file.
pub fn load<S>(
    path: &Path,
    build: impl FnOnce(&JobInputs, RevisionId) -> Result<S, Vec<scene::Issue>>,
) -> Result<Loaded<S>, CliError> {
    let text = files::read_scene(path)?;
    let invalid = |issues: Vec<scene::Issue>| CliError::InvalidScene {
        file: path.to_owned(),
        issues,
    };
    let (scene, revision) =
        scene::parse_with_revision(&text).map_err(|err| invalid(err.issues().to_vec()))?;
    let mut inputs = inputs(&scene);
    if let Some(desert) = &inputs.desert {
        let assets = files::read_assets(&files::assets_dir(path), &desert.grids)?;
        diff::columns::load_terrain(&mut inputs, &assets).map_err(invalid)?;
    }
    if let Some(image) = inputs.sky.image() {
        let assets =
            read_sky_image(Some(&files::assets_dir(path)), &image.asset).map_err(map_engine_err)?;
        diff::columns::load_sky_image(&mut inputs, &assets).map_err(invalid)?;
    }
    let source = build(&inputs, revision).map_err(invalid)?;
    Ok(Loaded {
        revision,
        inputs,
        source,
    })
}

/// Hash of everything besides the scene that decides a tile's pixels: the
/// oracle inputs as `diff::columns::inputs` builds them, and the build of
/// this program (the oracle code). Checkpointed tiles are reused only under
/// the same hash, so a rebuilt binary never mixes its pixels with an older
/// one's.
pub fn settings_hash(inputs: &JobInputs, build_identity: &[u8; 32]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"warp-sim tile settings v1\0");
    hasher.update(build_identity);
    hasher.update(format!("{:?}\0", inputs.metric).as_bytes());
    if let Some(v) = inputs.observer_velocity {
        hasher.update(format!("obs:{v:?}\0").as_bytes());
    }
    for part in [
        serde_json::to_string(&inputs.camera),
        serde_json::to_string(&inputs.settings),
    ] {
        // Serialising plain structs of numbers cannot fail; an empty part
        // would only make the hash coarser, never wrong across builds.
        hasher.update(part.unwrap_or_default().as_bytes());
        hasher.update(b"\0");
    }
    *hasher.finalize().as_bytes()
}

/// Identifies the running build: the package version and the BLAKE3 hash
/// of the executable.
pub fn build_identity() -> [u8; 32] {
    let executable = std::env::current_exe().and_then(std::fs::read).ok();
    identity_of(executable.as_deref())
}

/// The build identity of an executable with these bytes. Unknown bytes (an
/// unreadable executable) give an identity unique to this process: the
/// version alone would let two different builds reuse each other's tiles,
/// so such a render resumes nothing rather than risk it.
fn identity_of(executable: Option<&[u8]>) -> [u8; 32] {
    use std::hash::{BuildHasher, RandomState};

    let mut hasher = blake3::Hasher::new();
    hasher.update(concat!("warp-sim ", env!("CARGO_PKG_VERSION"), "\0").as_bytes());
    match executable {
        Some(contents) => hasher.update(contents),
        None => {
            for word in 0..4u8 {
                hasher.update(&RandomState::new().hash_one(word).to_le_bytes());
            }
            hasher.update(b"unreadable executable")
        }
    };
    *hasher.finalize().as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        let path = crate::test_support::fixture(name);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// Builds are told apart by their bytes; an executable that cannot be
    /// read never shares an identity, not even with itself on the next run.
    #[test]
    fn build_identity_never_falls_back_to_the_version_alone() {
        assert_eq!(identity_of(Some(b"build a")), identity_of(Some(b"build a")));
        assert_ne!(identity_of(Some(b"build a")), identity_of(Some(b"build b")));
        assert_ne!(identity_of(None), identity_of(None));
        assert_ne!(identity_of(None), identity_of(Some(b"")));
    }

    #[test]
    fn settings_hash_depends_on_inputs_and_build() {
        let scene = scene::parse(&fixture("schwarzschild-default.json")).unwrap();
        let a = inputs(&scene);
        let mut b = a.clone();
        b.settings.max_steps -= 1;
        let build = [7u8; 32];
        assert_eq!(settings_hash(&a, &build), settings_hash(&a.clone(), &build));
        assert_ne!(settings_hash(&a, &build), settings_hash(&b, &build));
        assert_ne!(settings_hash(&a, &build), settings_hash(&a, &[8u8; 32]));
        assert_eq!(build_identity(), build_identity());
    }
}
