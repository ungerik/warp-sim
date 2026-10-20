//! The validation ladder (milestone 1: columns one and three).
//!
//! This first slice compares the f32 GPU column with the f64 oracle the way
//! decision D17 defines it ([`acceptance`]), draws the displacement heatmap
//! ([`heatmap`]) and the charts ([`chart`]) of the evidence page
//! `docs/validation.md`, fills that page's generated blocks ([`page`]) and
//! stamps the evidence with the D18 fingerprint ([`stamp`]).
//! `tests/validation_page.rs` produces the page. The error atlas, travel-time
//! and frequency-shift heatmaps and the CI freshness check (task T5) build on
//! these pieces.

pub mod acceptance;
pub mod chart;
pub mod heatmap;
pub mod page;
mod record;
pub mod stamp;

pub use record::gpu_record;
