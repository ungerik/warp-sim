//! The validation ladder (milestone 1: columns one and three).
//!
//! A scene maps onto both columns through [`columns`], the GPU column at
//! the step tolerance its pixel size calls for ([`tolerance`]). The two are
//! compared the way decision D17 defines it ([`acceptance`]): pixel by
//! pixel in a still, and class by class over a frame sequence. The
//! comparison is drawn as heatmaps ([`heatmap`]) and charts ([`chart`]),
//! and the error atlas ([`atlas`]) records where the f32 column is weakest.
//! Everything measured for the evidence page `docs/validation.md` is one
//! [`evidence::Evidence`], from which its generated blocks ([`page`]) and
//! charts are made; [`html`] renders the page and [`stamp`] stamps it with
//! the D18 fingerprint. `tests/validation_page.rs` measures and writes the
//! page on a GPU; `tests/validation_files.rs` rebuilds it from the committed
//! data and checks it in CI.

pub mod acceptance;
pub mod atlas;
pub mod chart;
pub mod columns;
pub mod evidence;
pub mod heatmap;
pub mod html;
pub mod page;
mod record;
pub mod stamp;
pub mod tolerance;

pub use record::gpu_record;
