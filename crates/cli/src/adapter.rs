//! GPU detection for the GPU column. Never fails: a missing adapter, a
//! device that cannot be opened, or a wgpu panic while opening it is
//! reported and the render goes on with the oracle only.

use std::panic;

use render::{AdapterSummary, Frame, GpuJob, RenderError, Renderer, SessionOptions};

/// The line printed when there is no GPU adapter.
pub const NO_ADAPTER: &str = "no adapter, oracle only";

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
        let options = SessionOptions {
            probes: probes.to_vec(),
            ..Default::default()
        };
        Renderer::render(self, job, options, |_| {})
    }
}

/// What the render command found.
pub enum AdapterStatus<G> {
    /// `--oracle-only`: the adapter was not probed.
    Skipped,
    /// No usable adapter (or `WARP_SIM_NO_ADAPTER=1`).
    Missing,
    /// An adapter exists but its device could not be opened.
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
/// `oracle_only` nor `force_missing` is set.
pub fn detect<G>(
    oracle_only: bool,
    force_missing: bool,
    open: impl FnOnce() -> Result<G, RenderError>,
) -> AdapterStatus<G> {
    if oracle_only {
        return AdapterStatus::Skipped;
    }
    if force_missing {
        return AdapterStatus::Missing;
    }
    match open() {
        Ok(gpu) => AdapterStatus::Found(gpu),
        Err(RenderError::NoAdapter) => AdapterStatus::Missing,
        Err(err) => AdapterStatus::Unavailable(err.to_string()),
    }
}

/// [`Renderer::new`], with a panic inside wgpu treated as an unavailable
/// device (and its message suppressed: the status line says it all).
pub fn open_without_panicking() -> Result<Renderer, RenderError> {
    let previous_hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(Renderer::new);
    panic::set_hook(previous_hook);
    result.unwrap_or_else(|_| {
        Err(RenderError::Device(
            "wgpu panicked opening the device".into(),
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeGpu;

    #[test]
    fn oracle_only_skips_the_probe() {
        let status = detect::<FakeGpu>(true, false, || panic!("must not probe"));
        assert!(matches!(status, AdapterStatus::Skipped));
    }

    #[test]
    fn forced_missing_skips_the_probe() {
        let status = detect::<FakeGpu>(false, true, || panic!("must not probe"));
        assert!(matches!(status, AdapterStatus::Missing));
        assert_eq!(status.message(), "no adapter, oracle only");
    }

    #[test]
    fn open_result_decides() {
        let missing = detect::<FakeGpu>(false, false, || Err(RenderError::NoAdapter));
        assert!(matches!(missing, AdapterStatus::Missing));
        let broken = detect::<FakeGpu>(false, false, || Err(RenderError::Device("lost".into())));
        assert_eq!(
            broken.message(),
            "GPU unavailable (GPU device: lost), oracle only"
        );
        let found = detect(false, false, || Ok(FakeGpu::default()));
        assert_eq!(found.message(), "adapter: Test GPU (Metal, IntegratedGpu)");
    }
}
