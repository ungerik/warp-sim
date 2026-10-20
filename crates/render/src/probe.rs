//! The WGSL probe harness: evaluates the shader's provider interface at given
//! points so tests bound its drift from the f64 Rust metric (the GPU half of
//! the cross-language check the naga interface test cannot make).

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use metric::wgsl::SceneParams;

use crate::layout::{ProbeIn, ProbeOut};
use crate::shader::WORKGROUP_SIZE;
use crate::{RenderError, Renderer};

/// The WGSL provider's answers at one point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MetricSample {
    /// g_μν as `g[μ][ν]`.
    pub g: [[f32; 4]; 4],
    /// g^μν as `g_inv[μ][ν]`.
    pub g_inv: [[f32; 4]; 4],
    /// −Γ^μ_αβ k^α k^β.
    pub accel: [f32; 4],
    pub valid: bool,
    pub in_domain: bool,
    pub inside_horizon: bool,
}

impl Renderer {
    /// Evaluates `metric_at`, `geodesic_accel` and the three flags of the
    /// WGSL metric module under `params` at every (x, k) in `points`.
    pub fn probe_metric(
        &self,
        params: &SceneParams,
        points: &[([f32; 4], [f32; 4])],
    ) -> Result<Vec<MetricSample>, RenderError> {
        if points.is_empty() {
            return Ok(Vec::new());
        }
        let limit = self.limits().max_storage_buffer_binding_size / size_of::<ProbeOut>() as u64;
        if points.len() as u64 > limit {
            return Err(RenderError::Limit(format!(
                "{} probe points exceed the device's {limit}",
                points.len()
            )));
        }
        let device = &self.device;
        let input: Vec<ProbeIn> = points.iter().map(|&(x, k)| ProbeIn { x, k }).collect();
        let buffer = |label, size: u64, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        use wgpu::BufferUsages as U;
        let out_bytes = (points.len() * size_of::<ProbeOut>()) as u64;
        let probe_in = buffer(
            "probe in",
            size_of_val(input.as_slice()) as u64,
            U::STORAGE | U::COPY_DST,
        );
        let probe_out = buffer("probe out", out_bytes, U::STORAGE | U::COPY_SRC);
        let staging = buffer("probe staging", out_bytes, U::MAP_READ | U::COPY_DST);
        let scene = buffer(
            "probe scene",
            size_of::<SceneParams>() as u64,
            U::UNIFORM | U::COPY_DST,
        );
        self.queue
            .write_buffer(&probe_in, 0, bytemuck::cast_slice(&input));
        self.queue
            .write_buffer(&scene, 0, bytemuck::bytes_of(params));
        let io = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("probe io"),
            layout: &self.pipelines.probe_io_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: probe_in.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: probe_out.as_entire_binding(),
                },
            ],
        });
        let scene_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("probe scene"),
            layout: &self.pipelines.probe_scene_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: scene.as_entire_binding(),
            }],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut compute = encoder.begin_compute_pass(&Default::default());
            compute.set_pipeline(&self.pipelines.probe);
            compute.set_bind_group(0, &io, &[]);
            compute.set_bind_group(1, &scene_group, &[]);
            compute.dispatch_workgroups((points.len() as u32).div_ceil(WORKGROUP_SIZE), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&probe_out, 0, &staging, 0, out_bytes);
        let submission = self.queue.submit([encoder.finish()]);
        // 0 pending, 1 mapped, 2 failed.
        let mapped = Arc::new(AtomicU8::new(0));
        let flag = mapped.clone();
        staging.map_async(wgpu::MapMode::Read, .., move |result| {
            flag.store(if result.is_ok() { 1 } else { 2 }, Ordering::Release);
        });
        self.wait_until(Some(submission), || mapped.load(Ordering::Acquire) != 0)?;
        if mapped.load(Ordering::Acquire) != 1 {
            return Err(RenderError::Device(
                "mapping the probe readback failed".into(),
            ));
        }
        let out: Vec<ProbeOut> = bytemuck::pod_collect_to_vec(
            &staging
                .get_mapped_range(..)
                .map_err(|err| RenderError::Device(format!("probe readback: {err}")))?,
        );
        staging.unmap();
        Ok(out
            .into_iter()
            .map(|o| MetricSample {
                g: o.g,
                g_inv: o.g_inv,
                accel: o.accel,
                valid: o.flags[0] != 0,
                in_domain: o.flags[1] != 0,
                inside_horizon: o.flags[2] != 0,
            })
            .collect())
    }
}
