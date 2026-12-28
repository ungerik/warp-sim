//! The metric compiler (milestone 2).
//!
//! Metrics are specified once as symbolic expressions in [`expr::ExprGraph`]
//! (including task T13's implicit let-bound subexpression node
//! [`expr::ExprGraph::let_implicit`] for the Kerr-Schild radius), differentiated
//! automatically by [`ad`], lowered to structured SSA IR in [`ir`], and emitted
//! as `f64` Rust ([`emit_rust`]) and `f32` WGSL ([`emit_wgsl`]) targeting the
//! fixed provider interface defined by `metric` (including N-entity parameter
//! loops for composed ADM scenes).

pub mod ad;
pub mod builtins;
pub mod emit_rust;
pub mod emit_wgsl;
pub mod expr;
pub mod ir;
pub mod metric_spec;

pub use builtins::{
    compile_flat_slice, compile_flat_slice_pure_ad, compile_flat_slice_with_jet2, compile_kerr,
    compile_kerr_with_jet2, compile_schwarzschild, compile_schwarzschild_with_jet2,
};
pub use emit_rust::{emit_rust_composed_adm, emit_rust_metric};
pub use emit_wgsl::{
    WGSL_LONE_SOURCE_DEFAULTS, WGSL_PROVIDER_HEADER, emit_wgsl_composed_adm_fns,
    emit_wgsl_metric_fns, emit_wgsl_provider_module, emit_wgsl_single_provider,
};
pub use expr::{
    BinOp, CmpOp, CompileError, CompileLimits, Coord, Expr, ExprGraph, ExprId, LetBinding, LetId,
    LetKind, Momentum, ParamDecl, ParamId, UnOp,
};
pub use ir::{Program, ProgramStats};
pub use metric_spec::{
    CompiledComposedAdm, CompiledMetric, ComposedAdmSpec, MetricForm, MetricSpec, RawMetricJet2,
    SYM4_PAIRS,
};
