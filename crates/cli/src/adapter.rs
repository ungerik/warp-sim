//! GPU detection for the GPU column. Never fails: a missing adapter, a
//! device that cannot be opened, a software adapter not opted into, or a
//! wgpu panic while opening it is reported and the render goes on with the
//! oracle only.

use std::panic;

use render::{AdapterSummary, Frame, GpuJob, RenderError, Renderer, SessionOptions};

/// The line printed when there is no GPU adapter.
pub const NO_ADAPTER: &str = "no adapter, oracle only";

/// The environment variable that lets the GPU column run on a software
/// adapter.
pub const SOFTWARE_GPU_VAR: &str = "WARP_SIM_SOFTWARE_GPU";

/// The GPU column as the render command uses it; [`Renderer`] is the real
/// one, tests use a fake.
pub trait GpuColumn {
    /// The adapter the column renders on.
    fn adapter(&self) -> AdapterSummary;
    /// Renders `job` to completion, keeping the final rays of `probes`.
    fn render(&self, job: &GpuJob, probes: &[(u32, u32)]) -> Result<Frame, RenderError>;
}

impl GpuColumn for Renderer {
    fn adapter(&self) -> AdapterSummary {
        Renderer::adapter(self).clone()
    }

    fn render(&self, job: &GpuJob, probes: &[(u32, u32)]) -> Result<Frame, RenderError> {
        // The still needs colours and probes only, not the 16-byte
        // diagnostics texel of every pixel.
        let options = SessionOptions {
            probes: probes.to_vec(),
            read_diagnostics: false,
            ..Default::default()
        };
        // 8-bit PNG readback clamps to [0, 255]; force SDR tone mapping when a
        // voyage scene enables extended-range HDR so highlights are not clipped.
        if job.voyage.as_ref().is_some_and(|v| v.hdr) {
            let mut sdr_job = job.clone();
            if let Some(v) = &mut sdr_job.voyage {
                v.hdr = false;
            }
            return Renderer::render(self, &sdr_job, options, |_| {});
        }
        Renderer::render(self, job, options, |_| {})
    }
}

/// What the render command found.
pub enum AdapterStatus<G> {
    /// `--oracle-only`: the adapter was not probed.
    Skipped,
    /// No usable adapter (or `WARP_SIM_NO_ADAPTER=1`).
    Missing,
    /// An adapter exists but its device could not be opened, or it is a
    /// software adapter and [`SOFTWARE_GPU_VAR`] is not set.
    Unavailable(String),
    /// A GPU to render the GPU column on.
    Found(G),
}

impl<G: GpuColumn> AdapterStatus<G> {
    /// The status line for stderr.
    pub fn message(&self) -> String {
        match self {
            Self::Skipped => "oracle only (--oracle-only)".to_owned(),
            Self::Missing => NO_ADAPTER.to_owned(),
            Self::Unavailable(reason) => format!("GPU unavailable ({reason}), oracle only"),
            Self::Found(gpu) => {
                let a = gpu.adapter();
                format!("adapter: {} ({}, {})", a.name, a.backend, a.device_type)
            }
        }
    }
}

/// Decides the adapter status. `open` is only called when neither
/// `oracle_only` nor `force_missing` is set. A software adapter renders the
/// GPU column only with `allow_software`: it would trace every pixel on the
/// CPU, slowly, before the oracle even starts.
pub fn detect<G: GpuColumn>(
    oracle_only: bool,
    force_missing: bool,
    allow_software: bool,
    open: impl FnOnce() -> Result<G, RenderError>,
) -> AdapterStatus<G> {
    if oracle_only {
        return AdapterStatus::Skipped;
    }
    if force_missing {
        return AdapterStatus::Missing;
    }
    match open() {
        Ok(gpu) if gpu.adapter().is_software() && !allow_software => {
            AdapterStatus::Unavailable(format!(
                "{} is a software adapter; set {SOFTWARE_GPU_VAR}=1 to use it",
                gpu.adapter().name
            ))
        }
        Ok(gpu) => AdapterStatus::Found(gpu),
        Err(RenderError::NoAdapter) => AdapterStatus::Missing,
        Err(err) => AdapterStatus::Unavailable(err.to_string()),
    }
}

/// [`Renderer::new`], with a panic inside wgpu treated as an unavailable
/// device (and its message suppressed: the status line says it all).
pub fn open_without_panicking() -> Result<Renderer, RenderError> {
    catching_panics("opening the device", Renderer::new)
}

/// `work`, with a panic inside it (wgpu, a driver, an internal invariant)
/// turned into a device error naming `what` and its message suppressed; the
/// previous panic hook is restored afterwards.
pub fn catching_panics<T>(
    what: &str,
    work: impl FnOnce() -> Result<T, RenderError>,
) -> Result<T, RenderError> {
    let previous_hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(panic::AssertUnwindSafe(work));
    panic::set_hook(previous_hook);
    result.unwrap_or_else(|_| Err(RenderError::Device(format!("wgpu panicked {what}"))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeGpu;

    #[test]
    fn oracle_only_skips_the_probe() {
        let status = detect::<FakeGpu>(true, false, false, || panic!("must not probe"));
        assert!(matches!(status, AdapterStatus::Skipped));
    }

    #[test]
    fn forced_missing_skips_the_probe() {
        let status = detect::<FakeGpu>(false, true, false, || panic!("must not probe"));
        assert!(matches!(status, AdapterStatus::Missing));
        assert_eq!(status.message(), "no adapter, oracle only");
    }

    #[test]
    fn open_result_decides() {
        let missing = detect::<FakeGpu>(false, false, false, || Err(RenderError::NoAdapter));
        assert!(matches!(missing, AdapterStatus::Missing));
        let broken = detect::<FakeGpu>(false, false, false, || {
            Err(RenderError::Device("lost".into()))
        });
        assert_eq!(
            broken.message(),
            "GPU unavailable (GPU device: lost), oracle only"
        );
        let found = detect(false, false, false, || Ok(FakeGpu::default()));
        assert_eq!(found.message(), "adapter: Test GPU (Metal, IntegratedGpu)");
    }

    // Value: protects=detection never fails: a panic while opening the device (a wgpu or driver bug) is an unavailable GPU and the render goes on with the oracle; fails_when=catch_unwind is dropped or the hook is not restored; why_new=cycle-3 state-machines review (the open-panics cell had no test); seam=catching_panics (open_without_panicking passes Renderer::new); no_claim=which panics wgpu raises
    #[test]
    fn a_panic_opening_the_device_is_an_unavailable_gpu() {
        let status = detect(false, false, false, || {
            catching_panics::<FakeGpu>("opening the device", || panic!("driver"))
        });
        assert_eq!(
            status.message(),
            "GPU unavailable (GPU device: wgpu panicked opening the device), oracle only"
        );
        assert!(
            matches!(catching_panics("working", || Ok(7)), Ok(7)),
            "no panic, no error"
        );
    }

    // Value: protects=a software adapter (llvmpipe, lavapipe, WARP) does not trace the GPU column on the CPU before the oracle starts unless the user opts in; fails_when=the device-type test or the opt-in is dropped; why_new=D4 A of the ship review; seam=GpuColumn::adapter; no_claim=which adapter wgpu picks when a hardware one exists too
    #[test]
    fn software_adapters_need_an_opt_in() {
        let software = || {
            Ok(FakeGpu {
                software: true,
                ..Default::default()
            })
        };
        let refused = detect(false, false, false, software);
        assert_eq!(
            refused.message(),
            "GPU unavailable (Test GPU is a software adapter; set WARP_SIM_SOFTWARE_GPU=1 to use it), oracle only"
        );
        let allowed = detect(false, false, true, software);
        assert_eq!(allowed.message(), "adapter: Test GPU (Metal, Cpu)");
    }
}
