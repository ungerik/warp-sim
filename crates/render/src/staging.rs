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
    tag: u64,
    len: u64,
    submission: Option<wgpu::SubmissionIndex>,
}

pub(crate) struct StagingRing {
    slots: Vec<Slot>,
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
                len: 0,
                submission: None,
            })
            .collect();
        Self { slots }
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
    /// the copy into it) has run; `tag` orders the results.
    pub fn submitted(
        &mut self,
        slot: usize,
        tag: u64,
        len: u64,
        submission: wgpu::SubmissionIndex,
    ) {
        let s = &mut self.slots[slot];
        debug_assert_eq!(state(s), State::Copying);
        s.tag = tag;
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

    /// The bytes of every mapped slot, in tag order; the slots are free
    /// again afterwards.
    pub fn collect(&mut self) -> Result<Vec<(u64, Vec<u8>)>, RenderError> {
        let mut out = Vec::new();
        for s in &mut self.slots {
            match state(s) {
                State::Mapped => {
                    let bytes = s
                        .buffer
                        .get_mapped_range(0..s.len)
                        .map_err(|err| RenderError::Device(format!("staging buffer: {err}")))?
                        .to_vec();
                    s.buffer.unmap();
                    s.submission = None;
                    *s.state.lock().unwrap_or_else(|e| e.into_inner()) = State::Free;
                    out.push((s.tag, bytes));
                }
                State::Failed => {
                    return Err(RenderError::Device(
                        "mapping a staging buffer failed".into(),
                    ));
                }
                State::Free | State::Copying | State::Pending => {}
            }
        }
        out.sort_by_key(|(tag, _)| *tag);
        Ok(out)
    }

    /// Whether `slot`'s mapping has finished, successfully or not.
    pub fn is_settled(&self, slot: usize) -> bool {
        matches!(state(&self.slots[slot]), State::Mapped | State::Failed)
    }

    /// Slots submitted and not yet collected.
    pub fn pending(&self) -> usize {
        self.slots
            .iter()
            .filter(|s| matches!(state(s), State::Pending | State::Mapped))
            .count()
    }

    /// The submission of the oldest slot still mapping.
    pub fn oldest_pending(&self) -> Option<wgpu::SubmissionIndex> {
        self.slots
            .iter()
            .filter(|s| state(s) == State::Pending)
            .min_by_key(|s| s.tag)
            .and_then(|s| s.submission.clone())
    }
}
