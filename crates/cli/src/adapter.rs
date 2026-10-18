//! GPU adapter detection for the (future) GPU column. Never fails: a
//! missing adapter, or a wgpu panic while probing, is "no adapter".

use std::panic;

use render::AdapterSummary;

/// The line printed when there is no GPU adapter.
pub const NO_ADAPTER: &str = "no adapter, oracle only";

/// What the render command found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdapterStatus {
    /// `--oracle-only`: the adapter was not probed.
    Skipped,
    /// No usable adapter (or `WARP_SIM_NO_ADAPTER=1`).
    Missing,
    /// An adapter exists; the GPU column itself is not built yet (task T4).
    Found(AdapterSummary),
}

impl AdapterStatus {
    /// The status line for stderr.
    pub fn message(&self) -> String {
        match self {
            Self::Skipped => "oracle only (--oracle-only)".to_owned(),
            Self::Missing => NO_ADAPTER.to_owned(),
            Self::Found(summary) => format!(
                "adapter: {} ({}, {}); GPU column not built yet (task T4), oracle only",
                summary.name, summary.backend, summary.device_type
            ),
        }
    }
}

/// Decides the adapter status. `probe` is only called when neither
/// `oracle_only` nor `force_missing` is set.
pub fn detect(
    oracle_only: bool,
    force_missing: bool,
    probe: impl FnOnce() -> Option<AdapterSummary>,
) -> AdapterStatus {
    if oracle_only {
        return AdapterStatus::Skipped;
    }
    if force_missing {
        return AdapterStatus::Missing;
    }
    match probe() {
        Some(summary) => AdapterStatus::Found(summary),
        None => AdapterStatus::Missing,
    }
}

/// `render::probe_adapter`, with a panic inside wgpu treated as "no
/// adapter" (and its message suppressed: the status line says it all).
pub fn probe_without_panicking() -> Option<AdapterSummary> {
    let previous_hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(render::probe_adapter);
    panic::set_hook(previous_hook);
    result.unwrap_or(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary() -> AdapterSummary {
        AdapterSummary {
            name: "Test GPU".into(),
            backend: "Metal".into(),
            device_type: "IntegratedGpu".into(),
        }
    }

    #[test]
    fn oracle_only_skips_the_probe() {
        let status = detect(true, false, || panic!("must not probe"));
        assert_eq!(status, AdapterStatus::Skipped);
    }

    #[test]
    fn forced_missing_skips_the_probe() {
        let status = detect(false, true, || panic!("must not probe"));
        assert_eq!(status, AdapterStatus::Missing);
        assert_eq!(status.message(), "no adapter, oracle only");
    }

    #[test]
    fn probe_result_decides() {
        assert_eq!(detect(false, false, || None), AdapterStatus::Missing);
        let found = detect(false, false, || Some(summary()));
        assert_eq!(found, AdapterStatus::Found(summary()));
        assert_eq!(
            found.message(),
            "adapter: Test GPU (Metal, IntegratedGpu); GPU column not built yet (task T4), oracle only"
        );
    }
}
