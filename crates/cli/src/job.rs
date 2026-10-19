//! Scene to oracle job: the one place the CLI maps scene fields onto the
//! oracle's inputs.

use std::path::Path;

use geodesic::TerminationClass;
use metric::{Analytic, TracingDirection};
use oracle::{Camera, Job, JobError, PixelRecord, Settings};
use render::{CameraRays, GpuJob, GpuRay, GpuSettings};
use scene::{RevisionId, Scene};

use crate::error::CliError;
use crate::files;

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

/// A scene file after every check that runs before tracing.
pub struct Loaded<S> {
    pub revision: RevisionId,
    pub inputs: JobInputs,
    pub source: S,
}

/// Reads and validates the scene file at `path` and builds its tile source
/// with `build`: the checks `validate` and `render` share, so `validate`
/// never accepts a scene `render` rejects. Every rejection is an invalid
/// scene (exit 2) naming the file.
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
    let inputs = inputs(&scene);
    let source = build(&inputs, revision).map_err(invalid)?;
    Ok(Loaded {
        revision,
        inputs,
        source,
    })
}

/// Builds the oracle job. A `JobError` means the scene validator let
/// through something the oracle rejects; it is reported like a scene error
/// (exit 2), under `camera`, `entities`, `sky.r_sky` or `oracle.<field>`.
pub fn build(inputs: &JobInputs, revision: RevisionId) -> Result<Job, Vec<scene::Issue>> {
    Job::new(
        inputs.metric,
        inputs.camera.clone(),
        inputs.settings.clone(),
        *revision.as_bytes(),
    )
    .map_err(|err| vec![job_error_issue(&err)])
}

/// The GPU column's job for the same inputs: the oracle's camera tetrad
/// (both columns start each pixel's ray from the same f64 frame), the
/// scene's sky and capture margin, the oracle's length unit, and the f32
/// integrator's own `settings`.
pub fn gpu_job(
    inputs: &JobInputs,
    revision: RevisionId,
    settings: GpuSettings,
) -> Result<GpuJob, Vec<scene::Issue>> {
    let job = build(inputs, revision)?;
    let t = job.camera_tetrad();
    Ok(GpuJob {
        metric: inputs.metric,
        camera: CameraRays {
            position: t.position,
            u: t.u,
            forward: t.forward,
            right: t.right,
            up: t.up,
            tan_half_fov: t.tan_half_fov,
            aspect: t.aspect,
            width: inputs.camera.width,
            height: inputs.camera.height,
        },
        r_sky: inputs.settings.r_sky,
        capture_delta: inputs.settings.capture_delta,
        length_unit: job.length_unit(),
        revision: *revision.as_bytes(),
        settings,
    })
}

/// A GPU ray as an oracle record, so the two probe dumps compare field by
/// field: the f32 final state widened to f64 with the camera time added back
/// to τ, and the SKY observables evaluated on that state by
/// `oracle::sky_observables`, the oracle's own definition. One field differs
/// in meaning: the GPU re-projects the momentum onto the light cone after
/// every step, so its `max_null_drift` is the largest drift one step
/// introduced, where the oracle's is the drift accumulated along the ray.
pub fn gpu_record(ray: &GpuRay, inputs: &JobInputs) -> Result<PixelRecord, String> {
    let class = ray
        .class()
        .ok_or_else(|| format!("unknown termination class code {}", ray.status & 0xff))?;
    let tau = f64::from(ray.x[0]);
    let x = [
        inputs.camera.position[0] + tau,
        f64::from(ray.x[1]),
        f64::from(ray.x[2]),
        f64::from(ray.x[3]),
    ];
    let k = ray.k.map(f64::from);
    let (exit_direction, frequency_ratio) = if class == TerminationClass::Sky {
        let provider = inputs.metric.provider(TracingDirection::BackwardNull);
        oracle::sky_observables(&provider, &x, &k)
    } else {
        ([0.0; 3], 0.0)
    };
    Ok(PixelRecord {
        class,
        steps: ray.steps,
        rhs_evaluations: ray.rhs,
        exit_direction,
        travel_time: -tau,
        frequency_ratio,
        max_null_drift: f64::from(ray.max_drift),
        min_radius: f64::from(ray.min_radius),
        final_position: x,
        final_momentum: k,
    })
}

fn job_error_issue(err: &JobError) -> scene::Issue {
    let (path, message) = match err {
        JobError::Camera(message) => ("camera".to_owned(), message),
        JobError::Settings {
            field: "r_sky",
            message,
        } => ("sky.r_sky".to_owned(), message),
        JobError::Settings { field, message } => (format!("oracle.{field}"), message),
        JobError::Metric(message) => ("entities".to_owned(), message),
    };
    scene::Issue {
        path,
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

    /// The GPU job carries the oracle's tetrad and the scene's sky, and
    /// the camera ray it implies is the oracle's ray (to f64 rounding).
    #[test]
    fn gpu_job_uses_the_oracle_camera_frame() {
        let scene = scene::parse(&fixture("schwarzschild-default.json")).unwrap();
        let inputs = inputs(&scene);
        let revision = RevisionId([9; 32]);
        let gpu = gpu_job(&inputs, revision, GpuSettings::default()).unwrap();
        gpu.validate().unwrap();
        assert_eq!(gpu.metric, inputs.metric);
        assert_eq!((gpu.r_sky, gpu.capture_delta), (1e4, 0.01));
        assert_eq!(gpu.revision, [9; 32]);
        assert_eq!((gpu.camera.width, gpu.camera.height), (320, 180));
        let job = build(&inputs, revision).unwrap();
        let c = &gpu.camera;
        let (a, b) = (0.3 * c.tan_half_fov * c.aspect, -0.7 * c.tan_half_fov);
        let inv = 1.0 / (1.0 + a * a + b * b).sqrt();
        let k: Vec<f64> = (0..4)
            .map(|mu| (c.forward[mu] + a * c.right[mu] + b * c.up[mu]) * inv - c.u[mu])
            .collect();
        let oracle_k = job.ray_at(0.3, -0.7).k;
        for mu in 0..4 {
            assert!(
                (k[mu] - oracle_k[mu]).abs() < 1e-15,
                "{k:?} vs {oracle_k:?}"
            );
        }
    }

    /// A GPU ray becomes an oracle record: τ shifted back by the camera
    /// time, travel time −τ, the SKY observables from the shared definition.
    #[test]
    fn gpu_rays_become_oracle_records() {
        let mut value: serde_json::Value =
            serde_json::from_str(&fixture("schwarzschild-default.json")).unwrap();
        value["camera"]["time"] = 100.0.into();
        let inputs = inputs(&scene::parse(&value.to_string()).unwrap());
        let ray = GpuRay {
            x: [-1e4, 0.0, 1e4, 0.0],
            k: [-1.0, 0.0, 2.0, 0.0],
            min_radius: 3.5,
            max_drift: 1e-5,
            steps: 40,
            rhs: 250,
            status: TerminationClass::Sky.code(),
            ..Default::default()
        };
        let record = gpu_record(&ray, &inputs).unwrap();
        assert_eq!(record.class, TerminationClass::Sky);
        assert_eq!(record.final_position, [100.0 - 1e4, 0.0, 1e4, 0.0]);
        assert_eq!(record.travel_time, 1e4);
        assert_eq!(record.exit_direction, [0.0, 1.0, 0.0]);
        let provider = inputs.metric.provider(TracingDirection::BackwardNull);
        let (_, ratio) =
            oracle::sky_observables(&provider, &record.final_position, &record.final_momentum);
        assert_eq!(record.frequency_ratio, ratio);
        assert_eq!((record.steps, record.rhs_evaluations), (40, 250));
        assert_eq!(record.min_radius, 3.5);

        let captured = GpuRay {
            status: TerminationClass::Captured.code(),
            ..ray
        };
        let record = gpu_record(&captured, &inputs).unwrap();
        assert_eq!(
            (record.exit_direction, record.frequency_ratio),
            ([0.0; 3], 0.0)
        );
        let garbage = GpuRay {
            status: 0x77,
            ..ray
        };
        assert!(gpu_record(&garbage, &inputs).unwrap_err().contains("119"));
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
        assert_eq!(scene::NULL_TOLERANCE_FACTOR, oracle::NULL_TOLERANCE_FACTOR);
    }

    /// Scenes at the edges of what the validator accepts still build an
    /// oracle job, so `validate` and `render` agree on them.
    #[test]
    fn every_validated_boundary_scene_builds_a_job() {
        let base: serde_json::Value =
            serde_json::from_str(&fixture("schwarzschild-default.json")).unwrap();
        type Edit = fn(&mut serde_json::Value);
        let edits: [(&str, Edit); 12] = [
            ("tiny up", |v| {
                v["camera"]["up"] = serde_json::json!([0.0, 0.0, 1e-13])
            }),
            ("subnormal up", |v| {
                v["camera"]["up"] = serde_json::json!([0.0, 0.0, 1e-310])
            }),
            ("subnormal view vector", |v| {
                v["entities"] = serde_json::json!([]);
                v["camera"]["position"] = serde_json::json!([0.0, 0.0, 0.0]);
                v["camera"]["look_at"] = serde_json::json!([0.0, 1e-310, 0.0]);
            }),
            ("huge up", |v| {
                v["camera"]["up"] = serde_json::json!([0.0, 0.0, 1e300])
            }),
            ("tiny view vector", |v| {
                v["camera"]["look_at"] = serde_json::json!([0.0, -29.9999999999999, 0.0])
            }),
            ("huge view vector", |v| {
                v["camera"]["look_at"] = serde_json::json!([0.0, 1e300, 0.0])
            }),
            ("camera just outside the horizon", |v| {
                v["camera"]["position"] = serde_json::json!([0.0, -2.000001, 0.0])
            }),
            ("widest field of view", |v| {
                v["camera"]["vertical_fov_deg"] = serde_json::json!(179.9)
            }),
            ("smallest mass", |v| {
                v["entities"][0]["mass"] = serde_json::json!(scene::MIN_LENGTH)
            }),
            ("largest sky", |v| {
                v["sky"]["r_sky"] = serde_json::json!(scene::MAX_SKY_RADIUS)
            }),
            ("loosest tolerances", |v| {
                v["oracle"]["rtol"] = serde_json::json!(1e-3);
                v["oracle"]["atol"] = serde_json::json!(1e-3);
                v["oracle"]["null_tolerance"] = serde_json::json!(1.0);
            }),
            ("smallest capture margin and budget", |v| {
                v["oracle"]["capture_delta"] = serde_json::json!(1e-9);
                v["oracle"]["max_steps"] = serde_json::json!(1);
            }),
        ];
        for (label, edit) in edits {
            let mut v = base.clone();
            edit(&mut v);
            let text = v.to_string();
            let scene =
                scene::parse(&text).unwrap_or_else(|e| panic!("{label}: validator rejects: {e}"));
            let id = scene::revision_id(&text).unwrap();
            if let Err(issues) = build(&inputs(&scene), id) {
                panic!("{label}: the oracle rejects a validated scene: {issues:?}");
            }
        }
    }

    /// The validator and the oracle compare the same camera radius, so on
    /// the horizon and the sky sphere, to the last digit, they accept the
    /// same positions: a camera the oracle refuses is the validator's to
    /// report, with its message, and the editor sees it too.
    #[test]
    fn validator_and_oracle_draw_the_horizon_and_the_sky_alike() {
        let base = fixture("schwarzschild-default.json");
        let base_inputs = inputs(&scene::parse(&base).unwrap());
        let mut value: serde_json::Value = serde_json::from_str(&base).unwrap();
        let mut disagreements = Vec::new();
        for boundary in [2.0, base_inputs.settings.r_sky] {
            for i in 0..200 {
                // Directions spread over the sphere (a golden-angle spiral),
                // up perpendicular to each.
                let z = 1.0 - (2 * i + 1) as f64 / 200.0;
                let (sin, cos) = (i as f64 * 2.399_963_229_728_653).sin_cos();
                let s = (1.0 - z * z).sqrt();
                let up = [-s * sin, s * cos, 0.0];
                for ulps in -3..=3 {
                    let r = f64::from_bits(boundary.to_bits().wrapping_add_signed(ulps));
                    let position = [s * cos * r, s * sin * r, z * r];
                    value["camera"]["position"] = serde_json::json!(position);
                    value["camera"]["up"] = serde_json::json!(up);
                    let validated = scene::parse(&value.to_string()).is_ok();
                    let mut job = base_inputs.clone();
                    job.camera.position = [0.0, position[0], position[1], position[2]];
                    job.camera.forward = position.map(|c| -c);
                    job.camera.up = up;
                    let built = build(&job, RevisionId([0; 32])).is_ok();
                    if validated != built {
                        disagreements.push((position, validated, built));
                    }
                }
            }
        }
        assert!(disagreements.is_empty(), "{disagreements:?}");
    }

    #[test]
    fn job_errors_become_scene_issues_with_a_path() {
        let issue = job_error_issue(&JobError::Camera("inside the horizon".into()));
        assert_eq!(issue.path, "camera");
        assert!(issue.message.contains("inside the horizon"));
        let settings = |field| JobError::Settings {
            field,
            message: "x".into(),
        };
        assert_eq!(job_error_issue(&settings("rtol")).path, "oracle.rtol");
        assert_eq!(job_error_issue(&settings("r_sky")).path, "sky.r_sky");
    }

    /// The oracle's real settings errors land on paths the scene file has:
    /// the field names `Job::new` reports and this mapping agree.
    #[test]
    fn oracle_settings_errors_name_scene_paths() {
        let base = inputs(&scene::parse(&fixture("schwarzschild-default.json")).unwrap());
        type Edit = fn(&mut oracle::Settings);
        let cases: [(&str, Edit); 6] = [
            ("sky.r_sky", |s| s.r_sky = 0.0),
            ("oracle.capture_delta", |s| s.capture_delta = 1.0),
            ("oracle.rtol", |s| s.rtol = 0.0),
            ("oracle.atol", |s| s.atol = 0.0),
            ("oracle.max_steps", |s| s.max_steps = 0),
            ("oracle.null_tolerance", |s| s.null_tolerance = 0.0),
        ];
        for (path, edit) in cases {
            let mut inputs = base.clone();
            edit(&mut inputs.settings);
            let issues = build(&inputs, RevisionId([0; 32])).unwrap_err();
            assert_eq!(issues[0].path, path, "{issues:?}");
        }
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
