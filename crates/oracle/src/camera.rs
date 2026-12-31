//! The camera's orthonormal tetrad and its backward pixel rays.

use geodesic::RayState;
use metric::{Mat4, MetricProvider, Vec4, inner};

use crate::{Camera, JobError};

/// The camera's tetrad and the image size its pixel rays fill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CameraFrame {
    pub(crate) tetrad: CameraTetrad,
    width: u32,
    height: u32,
}

fn add_scaled(a: &Vec4, s: f64, b: &Vec4) -> Vec4 {
    [
        a[0] + s * b[0],
        a[1] + s * b[1],
        a[2] + s * b[2],
        a[3] + s * b[3],
    ]
}

/// `v` divided by its largest absolute component, so tiny and huge inputs
/// (both accepted by the scale-free scene validator) reach the metric norms
/// at order one; `None` for a zero or non-finite vector.
fn scaled(v: [f64; 3]) -> Option<[f64; 3]> {
    let m = v.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
    (m > 0.0 && m.is_finite()).then(|| [v[0] / m, v[1] / m, v[2] / m])
}

fn normalized(g: &Mat4, v: &Vec4) -> Option<Vec4> {
    let n2 = inner(g, v, v);
    if !(n2 > 1e-24 && n2.is_finite()) {
        return None;
    }
    let n = n2.sqrt();
    Some([v[0] / n, v[1] / n, v[2] / n, v[3] / n])
}

/// The camera's static observer u and orthonormal spatial triad, in the
/// chart backward null rays use, with the pinhole projection: the pixel ray
/// through normalised device coordinates (a, b) scaled by `tan_half_fov`
/// (and `aspect` horizontally) is k = (forward + a right + b up)/√(1 + a² + b²) − u.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraTetrad {
    /// Camera event (t, x, y, z).
    pub position: Vec4,
    pub u: Vec4,
    pub forward: Vec4,
    pub right: Vec4,
    pub up: Vec4,
    /// tan(vertical field of view / 2).
    pub tan_half_fov: f64,
    /// width / height.
    pub aspect: f64,
}

impl CameraFrame {
    #[allow(dead_code)]
    pub(crate) fn new<M: MetricProvider + ?Sized>(
        metric: &M,
        camera: &Camera,
    ) -> Result<Self, JobError> {
        Self::new_with_observer(metric, camera, None)
    }

    /// Builds an orthonormal camera tetrad for either the metric's static
    /// observer (`observer_velocity == None`) or an observer moving at
    /// coordinate 3-velocity `v = dx⃗/dt` (`xi = (1, v)`). For a constant-
    /// velocity warp bubble in comoving coordinates `x' = x − v t`, a camera
    /// at rest in the external universe has `observer_velocity = Some(-v)`,
    /// which is timelike everywhere outside the bubble (`g'(xi, xi) = -1`)
    /// at every speed, subluminal and superluminal alike.
    pub(crate) fn new_with_observer<M: MetricProvider + ?Sized>(
        metric: &M,
        camera: &Camera,
        observer_velocity: Option<[f64; 3]>,
    ) -> Result<Self, JobError> {
        let err = |msg: &str| JobError::Camera(msg.to_string());
        let x = camera.position;
        if !x.iter().all(|c| c.is_finite()) || !metric.valid(&x) {
            return Err(err("position is not a valid point of the metric"));
        }
        if !(camera.vertical_fov_deg > 0.0 && camera.vertical_fov_deg < 180.0) {
            return Err(err("vertical_fov_deg must be in (0, 180)"));
        }
        if camera.width == 0 || camera.height == 0 {
            return Err(err("width and height must be positive"));
        }
        let g = metric.metric(&x);
        let xi = match observer_velocity {
            Some(v) => {
                if !v.iter().all(|c| c.is_finite()) {
                    return Err(err("observer velocity must be finite"));
                }
                [1.0, v[0], v[1], v[2]]
            }
            None => metric.stationarity_frame(&x).ok_or_else(|| {
                err(
                    "no static observer at the camera position (inside a horizon, or where \
                     a warp bubble's flow outruns light?)",
                )
            })?,
        };
        let norm2 = -inner(&g, &xi, &xi);
        if !(norm2 > 0.0 && norm2.is_finite()) {
            return Err(err(if observer_velocity.is_some() {
                "the observer frame is not timelike at the camera position"
            } else {
                "the stationarity frame is not timelike at the camera position"
            }));
        }
        let s = 1.0 / norm2.sqrt();
        let u = [xi[0] * s, xi[1] * s, xi[2] * s, xi[3] * s];

        // Project onto the observer's rest space: v + g(v,u) u, since g(u,u) = −1.
        let project = |v: Vec4| add_scaled(&v, inner(&g, &v, &u), &u);
        let f3 =
            scaled(camera.forward).ok_or_else(|| err("forward direction is zero or not finite"))?;
        let up3 = scaled(camera.up).ok_or_else(|| err("up direction is zero or not finite"))?;
        let forward = normalized(&g, &project([0.0, f3[0], f3[1], f3[2]]))
            .ok_or_else(|| err("forward direction is zero"))?;
        let up_raw = project([0.0, up3[0], up3[1], up3[2]]);
        let up = normalized(
            &g,
            &add_scaled(&up_raw, -inner(&g, &up_raw, &forward), &forward),
        )
        .ok_or_else(|| err("up direction is parallel to the view direction"))?;
        let cross = [
            f3[1] * up3[2] - f3[2] * up3[1],
            f3[2] * up3[0] - f3[0] * up3[2],
            f3[0] * up3[1] - f3[1] * up3[0],
        ];
        let mut right = project([0.0, cross[0], cross[1], cross[2]]);
        right = add_scaled(&right, -inner(&g, &right, &forward), &forward);
        right = add_scaled(&right, -inner(&g, &right, &up), &up);
        let right = normalized(&g, &right)
            .ok_or_else(|| err("up direction is parallel to the view direction"))?;

        Ok(Self {
            tetrad: CameraTetrad {
                position: x,
                u,
                forward,
                right,
                up,
                tan_half_fov: libm::tan(0.5 * camera.vertical_fov_deg.to_radians()),
                aspect: camera.width as f64 / camera.height as f64,
            },
            width: camera.width,
            height: camera.height,
        })
    }

    /// Normalised device coordinates of the centre of pixel (`px`, `py`).
    pub(crate) fn pixel_ndc(&self, px: u32, py: u32) -> (f64, f64) {
        (
            2.0 * ((px as f64 + 0.5) / self.width as f64) - 1.0,
            1.0 - 2.0 * ((py as f64 + 0.5) / self.height as f64),
        )
    }

    /// The backward ray through (`ndc_x`, `ndc_y`): the past-directed null
    /// tangent k = −u + d for the unit viewing direction d in the observer's
    /// rest space, so g(k, u) = 1 (camera frequency 1).
    pub(crate) fn ray(&self, ndc_x: f64, ndc_y: f64) -> RayState {
        let t = &self.tetrad;
        let a = ndc_x * t.tan_half_fov * t.aspect;
        let b = ndc_y * t.tan_half_fov;
        let inv = 1.0 / (1.0 + a * a + b * b).sqrt();
        let mut k = [0.0; 4];
        for mu in 0..4 {
            let d = (t.forward[mu] + a * t.right[mu] + b * t.up[mu]) * inv;
            k[mu] = d - t.u[mu];
        }
        RayState { x: t.position, k }
    }
}
