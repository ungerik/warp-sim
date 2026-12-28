//! Generates the `f64` Rust metric kernels and the `f32` WGSL metric module
//! from single symbolic definitions in `metric-compiler` (milestone 2, premise 10).

use std::env;
use std::fs;
use std::path::PathBuf;

use metric_compiler::{
    CompileLimits, compile_flat_slice_with_jet2, compile_kerr_with_jet2,
    compile_schwarzschild_with_jet2, emit_rust_composed_adm, emit_rust_metric,
    emit_wgsl_provider_module,
};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=shaders/metric.wgsl");
    println!("cargo:rerun-if-changed=shaders/charged_holes.wgsl");

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR set by cargo"));
    // Tier-2 second derivatives of Kerr and FlatSlice share large DAGs (up to
    // ~4k nodes); raise max_nodes for build-time compilation while keeping
    // bounded depth.
    let limits = CompileLimits {
        max_nodes: 65_536,
        max_depth: 512,
    };

    let schw = compile_schwarzschild_with_jet2(limits).expect("compile Schwarzschild");
    let kerr = compile_kerr_with_jet2(limits).expect("compile Kerr");
    let flat = compile_flat_slice_with_jet2(limits).expect("compile FlatSlice");

    fs::write(
        out_dir.join("compiled_schwarzschild.rs"),
        emit_rust_metric(&schw),
    )
    .expect("write compiled_schwarzschild.rs");

    fs::write(out_dir.join("compiled_kerr.rs"), emit_rust_metric(&kerr))
        .expect("write compiled_kerr.rs");

    fs::write(
        out_dir.join("compiled_flat_slice.rs"),
        emit_rust_composed_adm(&flat),
    )
    .expect("write compiled_flat_slice.rs");

    // The hand-written Majumdar–Papapetrou kernels go before the helpers
    // that dispatch to them.
    let charged =
        fs::read_to_string("shaders/charged_holes.wgsl").expect("read shaders/charged_holes.wgsl");
    let helpers = fs::read_to_string("shaders/metric.wgsl").expect("read shaders/metric.wgsl");
    let helpers = format!("{charged}\n{helpers}");
    let wgsl = emit_wgsl_provider_module(&schw, &kerr, &flat, &helpers);

    fs::write(out_dir.join("metric.wgsl"), wgsl).expect("write generated metric.wgsl");
}
