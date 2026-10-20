//! The validation ladder (milestone 1: columns one and three).
//!
//! This first slice compares the f32 GPU column with the f64 oracle the way
//! decision D17 defines it ([`acceptance`]), draws the displacement heatmap
//! ([`heatmap`]) and the charts ([`chart`]) of the evidence page
//! `docs/validation.md`, fills that page's generated blocks ([`page`]),
//! renders it as HTML ([`html`]) and stamps the evidence with the D18
//! fingerprint ([`stamp`]). `tests/validation_page.rs` produces the page;
//! `tests/validation_files.rs` checks the committed evidence in CI. The error
//! atlas and the travel-time and frequency-shift heatmaps (task T5) build on
//! these pieces.

pub mod acceptance;
pub mod chart;
pub mod heatmap;
pub mod html;
pub mod page;
mod record;
pub mod stamp;

pub use record::gpu_record;
