//! Scene to oracle job: the one place the CLI maps scene fields onto the
//! oracle's inputs.

use metric::Analytic;
use oracle::{Camera, Job, JobError, Settings};
use scene::{RevisionId, Scene};

/// Everything `oracle::Job::new` takes besides the revision.
#[derive(Clone, Debug, PartialEq)]
pub struct JobInputs {
    pub metric: Analytic,
    pub camera: Camera,
    pub settings: Settings,
}

/// Maps a validated scene onto the oracle's inputs: a black hole becomes
/// Schwarzschild of its mass (spin 0 and the origin are guaranteed by
/// validation), no entity is Minkowski; the camera event is (time,
/// position) and its forward vector `look_at − position`.
pub fn inputs(scene: &Scene) -> JobInputs {
    let metric = match scene.black_hole() {
        Some(bh) => Analytic::Schwarzschild { mass: bh.mass },
        None => Analytic::Minkowski,
    };
    let c = &scene.camera;
    let camera = Camera {
        position: [c.time, c.position[0], c.position[1], c.position[2]],
        forward: [
            c.look_at[0] - c.position[0],
            c.look_at[1] - c.position[1],
            c.look_at[2] - c.position[2],
        ],
        up: c.up,
        vertical_fov_deg: c.vertical_fov_deg,
        width: c.width,
        height: c.height,
    };
    let o = &scene.oracle;
    let settings = Settings {
        r_sky: scene.sky.r_sky,
        capture_delta: o.capture_delta,
        rtol: o.rtol,
        atol: o.atol,
        max_steps: o.max_steps,
        null_tolerance: o.null_tolerance,
    };
    JobInputs {
        metric,
        camera,
        settings,
    }
}

/// Builds the oracle job. A `JobError` means the scene validator let
/// through something the oracle rejects; it is reported like a scene error
/// (exit 2), under `camera` or `oracle`.
pub fn build(inputs: &JobInputs, revision: RevisionId) -> Result<Job, Vec<scene::Issue>> {
    Job::new(
        inputs.metric,
        inputs.camera.clone(),
        inputs.settings.clone(),
        *revision.as_bytes(),
    )
    .map_err(|err| vec![job_error_issue(&err)])
}

fn job_error_issue(err: &JobError) -> scene::Issue {
    let (path, message) = match err {
        JobError::Camera(message) => ("camera", message),
        JobError::Settings(message) => ("oracle", message),
        JobError::Metric(message) => ("entities", message),
    };
    scene::Issue {
        path: path.to_owned(),
        message: format!("rejected by the oracle: {message}"),
    }
}

/// Hash of everything besides the scene that decides a tile's pixels: the
/// oracle inputs as built by this mapping, and the build of this program
/// (the oracle code). Checkpointed tiles are reused only under the same
/// hash, so a rebuilt binary never mixes its pixels with an older one's.
pub fn settings_hash(inputs: &JobInputs, build_identity: &[u8; 32]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"warp-sim tile settings v1\0");
    hasher.update(build_identity);
    hasher.update(format!("{:?}\0", inputs.metric).as_bytes());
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
/// of the executable. Falls back to the version alone if the executable
/// cannot be read.
pub fn build_identity() -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(concat!("warp-sim ", env!("CARGO_PKG_VERSION"), "\0").as_bytes());
    if let Ok(exe) = std::env::current_exe()
        && let Ok(contents) = std::fs::read(exe)
    {
        hasher.update(&contents);
    }
    *hasher.finalize().as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/scenes")
            .join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn schwarzschild_scene_maps_onto_the_oracle() {
        let scene = scene::parse(&fixture("schwarzschild-default.json")).unwrap();
        let inputs = inputs(&scene);
        assert_eq!(inputs.metric, Analytic::Schwarzschild { mass: 1.0 });
        assert_eq!(
            inputs.camera,
            Camera {
                position: [0.0, 0.0, -30.0, 0.0],
                forward: [0.0, 30.0, 0.0],
                up: [0.0, 0.0, 1.0],
                vertical_fov_deg: 60.0,
                width: 320,
                height: 180,
            }
        );
        assert_eq!(inputs.settings, Settings::default());
    }

    #[test]
    fn empty_scene_is_minkowski() {
        let scene = scene::parse(&fixture("minkowski.json")).unwrap();
        assert_eq!(inputs(&scene).metric, Analytic::Minkowski);
    }

    #[test]
    fn camera_time_and_sky_radius_are_carried() {
        let mut value: serde_json::Value =
            serde_json::from_str(&fixture("schwarzschild-default.json")).unwrap();
        value["camera"]["time"] = 12.5.into();
        value["camera"]["look_at"] = serde_json::json!([1.0, 2.0, 3.0]);
        value["sky"]["r_sky"] = 500.0.into();
        value["oracle"]["max_steps"] = 77.into();
        let scene = scene::parse(&value.to_string()).unwrap();
        let inputs = inputs(&scene);
        assert_eq!(inputs.camera.position, [12.5, 0.0, -30.0, 0.0]);
        assert_eq!(inputs.camera.forward, [1.0, 32.0, 3.0]);
        assert_eq!(inputs.settings.r_sky, 500.0);
        assert_eq!(inputs.settings.max_steps, 77);
    }

    /// The scene crate hard-codes the oracle defaults (it does not depend on
    /// the oracle); this keeps the two in step.
    #[test]
    fn scene_defaults_equal_oracle_defaults() {
        let defaults = Settings::default();
        let sky = scene::Sky::default();
        let oracle = scene::OracleSettings::default();
        assert_eq!(sky.r_sky, defaults.r_sky);
        assert_eq!(oracle.rtol, defaults.rtol);
        assert_eq!(oracle.atol, defaults.atol);
        assert_eq!(oracle.capture_delta, defaults.capture_delta);
        assert_eq!(oracle.max_steps, defaults.max_steps);
        assert_eq!(oracle.null_tolerance, defaults.null_tolerance);
    }

    #[test]
    fn job_errors_become_scene_issues_with_a_path() {
        let issue = job_error_issue(&JobError::Camera("inside the horizon".into()));
        assert_eq!(issue.path, "camera");
        assert!(issue.message.contains("inside the horizon"));
        assert_eq!(
            job_error_issue(&JobError::Settings("x".into())).path,
            "oracle"
        );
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
