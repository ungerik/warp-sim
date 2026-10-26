//! A ring of staging buffers for GPU-to-CPU readback. A slot is copied into
//! in a submission and mapped after it; the CPU collects mapped slots when it
//! next looks, so no dispatch ever waits for a map, and a full ring only makes
//! the CPU wait for the oldest submission (whose work is long queued).

use std::sync::{Arc, Mutex};

use crate::RenderError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Free,
    /// Acquired; the copy is being encoded.
    Copying,
    /// Submitted and mapping.
    Pending,
    Mapped,
    Failed,
}

struct Slot {
    buffer: wgpu::Buffer,
    state: Arc<Mutex<State>>,
    /// The caller's label for the result (a batch serial).
    tag: u64,
    /// Submission order across the ring: several slots may share a tag.
    sequence: u64,
    len: u64,
    submission: Option<wgpu::SubmissionIndex>,
}

pub(crate) struct StagingRing {
    slots: Vec<Slot>,
    submitted: u64,
}

impl Drop for StagingRing {
    /// Frees the staging buffers now: wgpu's WebGPU backend releases
    /// nothing when a buffer is dropped, and a live view replaces sessions,
    /// and with them their rings, as the preview size changes.
    fn drop(&mut self) {
        for slot in &self.slots {
            slot.buffer.destroy();
        }
    }
}

fn state(slot: &Slot) -> State {
    *slot.state.lock().unwrap_or_else(|e| e.into_inner())
}

impl StagingRing {
    /// `count` staging buffers of `size` bytes each.
    pub fn new(device: &wgpu::Device, count: usize, size: u64, label: &str) -> Self {
        let slots = (0..count)
            .map(|_| Slot {
                buffer: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                state: Arc::new(Mutex::new(State::Free)),
                tag: 0,
                sequence: 0,
                len: 0,
                submission: None,
            })
            .collect();
        Self {
            slots,
            submitted: 0,
        }
    }

    /// A free slot to copy into, or `None` when every slot is in use.
    pub fn acquire(&mut self) -> Option<usize> {
        let index = self.slots.iter().position(|s| state(s) == State::Free)?;
        *self.slots[index]
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = State::Copying;
        Some(index)
    }

    /// The staging buffer of an acquired slot.
    pub fn buffer(&self, slot: usize) -> &wgpu::Buffer {
        &self.slots[slot].buffer
    }

    /// Starts mapping `len` bytes of `slot` once `submission` (which holds
    /// the copy into it) has run; `tag` labels the result.
    pub fn submitted(
        &mut self,
        slot: usize,
        tag: u64,
        len: u64,
        submission: wgpu::SubmissionIndex,
    ) {
        self.submitted += 1;
        let s = &mut self.slots[slot];
        debug_assert_eq!(state(s), State::Copying);
        s.tag = tag;
        s.sequence = self.submitted;
        s.len = len;
        s.submission = Some(submission);
        *s.state.lock().unwrap_or_else(|e| e.into_inner()) = State::Pending;
        let flag = s.state.clone();
        s.buffer
            .map_async(wgpu::MapMode::Read, 0..len, move |result| {
                *flag.lock().unwrap_or_else(|e| e.into_inner()) = match result {
                    Ok(()) => State::Mapped,
                    Err(_) => State::Failed,
                };
            });
    }

    /// Hands the tag and the mapped bytes of every mapped slot to `visit`,
    /// in submission order, straight from the mapping; the slots are free
    /// again afterwards.
    pub fn collect(&mut self, mut visit: impl FnMut(u64, &[u8])) -> Result<(), RenderError> {
        if self.slots.iter().any(|s| state(s) == State::Failed) {
            return Err(RenderError::Device(
                "mapping a staging buffer failed".into(),
            ));
        }
        let mut mapped: Vec<usize> = (0..self.slots.len())
            .filter(|&i| state(&self.slots[i]) == State::Mapped)
            .collect();
        mapped.sort_by_key(|&i| self.slots[i].sequence);
        for i in mapped {
            let s = &mut self.slots[i];
            {
                let bytes = s
                    .buffer
                    .get_mapped_range(0..s.len)
                    .map_err(|err| RenderError::Device(format!("staging buffer: {err}")))?;
                visit(s.tag, &bytes);
            }
            s.buffer.unmap();
            s.submission = None;
            *s.state.lock().unwrap_or_else(|e| e.into_inner()) = State::Free;
        }
        Ok(())
    }

    /// Whether `slot`'s mapping has finished, successfully or not.
    pub fn is_settled(&self, slot: usize) -> bool {
        matches!(state(&self.slots[slot]), State::Mapped | State::Failed)
    }

    /// Slots submitted and not yet collected; a failed slot counts, so the
    /// caller goes on to [`StagingRing::collect`] and sees the failure.
    pub fn pending(&self) -> usize {
        self.slots
            .iter()
            .filter(|s| matches!(state(s), State::Pending | State::Mapped | State::Failed))
            .count()
    }

    /// The oldest slot still mapping and its submission.
    pub fn oldest_pending(&self) -> Option<(usize, wgpu::SubmissionIndex)> {
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, s)| state(s) == State::Pending)
            .min_by_key(|(_, s)| s.sequence)
            .and_then(|(i, s)| Some((i, s.submission.clone()?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Value: protects=a dropped staging ring destroys its buffers at once (a live view makes a new session, with its counter ring, at every preview size change, and wgpu's WebGPU backend frees nothing on drop); fails_when=StagingRing's Drop stops destroying them; why_new=state-machines review, T14 fifth pass (the session drop test probes every resource but the rings); seam=natively a destroyed buffer fails validation when written; no_claim=the browser's own accounting
    #[test]
    fn a_dropped_ring_destroys_its_buffers() {
        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        let ring = StagingRing::new(&r.device, 3, 4, "test");
        let buffers: Vec<wgpu::Buffer> = (0..3).map(|k| ring.buffer(k).clone()).collect();
        let fails = |b: &wgpu::Buffer| {
            let scope = r.device.push_error_scope(wgpu::ErrorFilter::Validation);
            r.queue.write_buffer(b, 0, &[0; 4]);
            pollster::block_on(scope.pop()).is_some()
        };
        assert!(
            buffers.iter().all(|b| !fails(b)),
            "each probe works before the drop"
        );
        drop(ring);
        assert!(
            buffers.iter().all(fails),
            "the ring's buffers are destroyed"
        );
    }

    // Value: protects=a ring dropped while a slot is mapped and not yet collected (a preview session replaced after its readback mapped, in a browser) destroys that buffer too, leaves no device error, and the renderer renders on; fails_when=Drop skips mapped slots or destroying a mapped buffer breaks the next render; why_new=state-machines review, T14 sixth pass; seam=natively a destroyed buffer fails validation when written; no_claim=the browser's own accounting
    #[test]
    fn a_ring_dropped_with_a_mapped_slot_destroys_it() {
        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        let mut ring = StagingRing::new(&r.device, 1, 4, "test");
        let slot = ring.acquire().expect("a free slot");
        let submission = r.queue.submit([]);
        ring.submitted(slot, 0, 4, submission.clone());
        r.wait_until(Some(submission), || ring.is_settled(slot))
            .expect("mapped");
        let buffer = ring.buffer(slot).clone();
        drop(ring);
        // Unmapped first: a write to a mapped buffer fails whether or not it
        // was destroyed; to a destroyed one it fails either way.
        let scope = r.device.push_error_scope(wgpu::ErrorFilter::Validation);
        buffer.unmap();
        r.queue.write_buffer(&buffer, 0, &[0; 4]);
        assert!(
            pollster::block_on(scope.pop()).is_some(),
            "the mapped buffer is destroyed"
        );
        r.render(&crate::job::tests::job(), Default::default(), |_| {})
            .expect("a render after the drop");
    }

    // Value: protects=a ring dropped while a slot's map is still pending (an obsolete preview session replaced right after its step submitted a readback) destroys that buffer, aborts the map without a device error or a panic, and the renderer renders on; fails_when=Drop skips pending slots, or an aborted map reports an error or panics; why_new=state-machines review, T14 seventh pass; seam=natively a destroyed buffer fails validation when written; no_claim=the browser's own accounting
    #[test]
    fn a_ring_dropped_with_a_pending_slot_destroys_it() {
        let Some(r) = crate::present::tests::renderer() else {
            return;
        };
        let mut ring = StagingRing::new(&r.device, 1, 4, "test");
        let slot = ring.acquire().expect("a free slot");
        let submission = r.queue.submit([]);
        ring.submitted(slot, 0, 4, submission.clone());
        let buffer = ring.buffer(slot).clone();
        // Its map still pending.
        drop(ring);
        r.wait(Some(submission))
            .expect("the aborted map leaves no device error");
        // Had the drop skipped it, the map would have finished: unmapped, it
        // would take the write.
        let scope = r.device.push_error_scope(wgpu::ErrorFilter::Validation);
        buffer.unmap();
        r.queue.write_buffer(&buffer, 0, &[0; 4]);
        assert!(
            pollster::block_on(scope.pop()).is_some(),
            "the pending buffer is destroyed"
        );
        r.render(&crate::job::tests::job(), Default::default(), |_| {})
            .expect("a render after the drop");
    }

    // Value: protects=a failed mapping makes collect fail, and keeps failing, instead of returning no data as if nothing were ready; fails_when=the Failed state is skipped like Pending or reset to Free; why_new=no test reaches a failed map; seam=none; no_claim=how wgpu reports device loss
    #[test]
    fn a_failed_mapping_fails_collect_and_stays_failed() {
        if std::env::var("WARP_GPU_TESTS").as_deref() != Ok("1") {
            return;
        }
        // Its own Renderer: the destroyed buffer also records a device error.
        let r = crate::Renderer::new().expect("WARP_GPU_TESTS=1 needs a GPU");
        let mut ring = StagingRing::new(&r.device, 1, 4, "test");
        let slot = ring.acquire().expect("a free slot");
        ring.buffer(slot).destroy();
        let submission = r.queue.submit([]);
        ring.submitted(slot, 0, 4, submission.clone());
        let _ = r.wait_until(Some(submission), || ring.is_settled(slot));
        assert!(matches!(
            ring.collect(|_, _| panic!("nothing mapped")),
            Err(RenderError::Device(_))
        ));
        assert!(ring.collect(|_, _| ()).is_err(), "Failed is sticky");
        assert_eq!(ring.pending(), 1, "a failed slot is still outstanding");
        assert_eq!(ring.acquire(), None);
    }
}
