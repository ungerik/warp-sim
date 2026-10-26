//! Which batch of rays is traced next, on which scene revision: the pure
//! half of the dispatch loop, so the revision rules are tested without a GPU.
//!
//! A frame is split into batches of consecutive pixels (the ray-state buffer
//! holds one batch). Batches run one after another. Publishing a new revision
//! queues every batch again on it, because the whole image must come to show
//! the new scene; the batch in flight either finishes on the revision it
//! started on ([`EditPolicy::Finish`]) or has its active rays cancelled
//! ([`EditPolicy::Cancel`]). A revision stays pinned while it is the latest
//! or the in-flight batch runs on it, so at most two are pinned at once.

use std::collections::VecDeque;
use std::ops::Range;

/// What happens to the batch in flight when a new revision is published.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditPolicy {
    /// Its rays finish on the revision they started on.
    Finish,
    /// Its active rays end CANCELLED now.
    Cancel,
}

/// Splits `pixels` row-major pixels into batches of at most `batch_size`.
pub fn batches(pixels: u32, batch_size: u32) -> Vec<Range<u32>> {
    assert!(batch_size > 0, "batch_size must be positive");
    (0..pixels.div_ceil(batch_size))
        .map(|b| b * batch_size..pixels.min((b + 1) * batch_size))
        .collect()
}

/// A published revision, numbered in publication order.
pub type Generation = u64;

/// A batch handed out for tracing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assignment {
    /// Index into the frame's batches.
    pub batch: usize,
    /// The revision its rays are traced on.
    pub generation: Generation,
}

/// The batch queue of one frame.
#[derive(Clone, Debug)]
pub struct Schedule {
    batch_count: usize,
    latest: Generation,
    pending: VecDeque<usize>,
    current: Option<Assignment>,
}

impl Schedule {
    /// Every batch queued on generation 0.
    pub fn new(batch_count: usize) -> Self {
        Self {
            batch_count,
            latest: 0,
            pending: (0..batch_count).collect(),
            current: None,
        }
    }

    /// The newest published generation.
    pub fn latest(&self) -> Generation {
        self.latest
    }

    /// The batch in flight.
    pub fn current(&self) -> Option<Assignment> {
        self.current
    }

    /// Starts the next pending batch on the latest generation. Panics while
    /// a batch is in flight.
    pub fn start_next(&mut self) -> Option<Assignment> {
        assert!(self.current.is_none(), "a batch is already in flight");
        let batch = self.pending.pop_front()?;
        let assignment = Assignment {
            batch,
            generation: self.latest,
        };
        self.current = Some(assignment);
        Some(assignment)
    }

    /// Marks the batch in flight finished (or cancelled) and returns it.
    pub fn complete_current(&mut self) -> Option<Assignment> {
        self.current.take()
    }

    /// Publishes a new generation: every batch is queued again on it. With
    /// [`EditPolicy::Cancel`] the batch in flight is returned for
    /// cancellation and no longer counts as in flight; with
    /// [`EditPolicy::Finish`] it stays in flight on its own generation.
    pub fn publish(&mut self, policy: EditPolicy) -> (Generation, Option<Assignment>) {
        self.latest += 1;
        self.pending = (0..self.batch_count).collect();
        let cancelled = match policy {
            EditPolicy::Cancel => self.current.take(),
            EditPolicy::Finish => None,
        };
        (self.latest, cancelled)
    }

    /// Queues every batch again on the latest generation, once all are
    /// traced on it: the next anti-aliasing sample. Panics while a batch is
    /// in flight or queued.
    pub fn requeue(&mut self) {
        assert!(self.is_done(), "the latest generation is not traced yet");
        self.pending = (0..self.batch_count).collect();
    }

    /// Whether `batch` waits to be traced on the latest generation.
    pub fn is_queued(&self, batch: usize) -> bool {
        self.pending.contains(&batch)
    }

    /// Whether every batch has been traced on the latest generation.
    pub fn is_done(&self) -> bool {
        self.current.is_none() && self.pending.is_empty()
    }

    /// Whether `generation` must stay pinned: it is the latest, or the
    /// batch in flight runs on it.
    pub fn is_pinned(&self, generation: Generation) -> bool {
        generation == self.latest || self.current.is_some_and(|c| c.generation == generation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batches_cover_the_pixels_once() {
        assert_eq!(batches(10, 4), vec![0..4, 4..8, 8..10]);
        assert_eq!(batches(8, 4), vec![0..4, 4..8]);
        assert_eq!(batches(3, 100), vec![0..3]);
        assert!(batches(0, 4).is_empty());
        // No overflow at the largest image (16384² pixels).
        let all = batches(16_384 * 16_384, 1 << 20);
        assert_eq!(all.len(), 256);
        assert_eq!(all.last().unwrap().end, 16_384 * 16_384);
    }

    fn drain(s: &mut Schedule) -> Vec<Assignment> {
        let mut out = Vec::new();
        while let Some(a) = s.start_next() {
            out.push(a);
            s.complete_current();
        }
        out
    }

    #[test]
    fn batches_run_in_order_on_generation_zero() {
        let mut s = Schedule::new(3);
        let order: Vec<_> = drain(&mut s).iter().map(|a| a.batch).collect();
        assert_eq!(order, vec![0, 1, 2]);
        assert!(s.is_done());
        assert_eq!(s.start_next(), None);
    }

    // Value: protects=the live view's progress readout knows which batches still wait: queued until started, not while in flight or done, queued again after a publish; fails_when=is_queued reads the wrong queue or publish stops re-queueing; why_new=Session::traced_fraction is new (task T8); seam=none; no_claim=the pixel counts
    #[test]
    fn queued_batches_are_the_ones_waiting() {
        let mut s = Schedule::new(2);
        assert!(s.is_queued(0) && s.is_queued(1));
        s.start_next();
        assert!(!s.is_queued(0) && s.is_queued(1));
        s.complete_current();
        assert!(!s.is_queued(0));
        s.publish(EditPolicy::Finish);
        assert!(s.is_queued(0) && s.is_queued(1));
    }

    /// Finish: the batch in flight keeps its generation, every batch is
    /// traced again on the new one, and the old generation is released as
    /// soon as its batch completes.
    #[test]
    fn finish_policy_keeps_the_batch_in_flight_on_its_generation() {
        let mut s = Schedule::new(3);
        s.start_next();
        s.complete_current();
        let in_flight = s.start_next().unwrap();
        assert_eq!(
            in_flight,
            Assignment {
                batch: 1,
                generation: 0
            }
        );

        let (generation, cancelled) = s.publish(EditPolicy::Finish);
        assert_eq!((generation, cancelled), (1, None));
        assert_eq!(s.current(), Some(in_flight));
        assert!(s.is_pinned(0) && s.is_pinned(1));
        assert!(!s.is_done());

        assert_eq!(s.complete_current(), Some(in_flight));
        assert!(!s.is_pinned(0), "the old generation is released");
        let rest = drain(&mut s);
        assert_eq!(
            rest,
            (0..3)
                .map(|batch| Assignment {
                    batch,
                    generation: 1
                })
                .collect::<Vec<_>>()
        );
        assert!(s.is_done());
    }

    /// Cancel: the batch in flight is handed back for cancellation at once.
    #[test]
    fn cancel_policy_returns_the_batch_in_flight() {
        let mut s = Schedule::new(2);
        let in_flight = s.start_next().unwrap();
        let (generation, cancelled) = s.publish(EditPolicy::Cancel);
        assert_eq!((generation, cancelled), (1, Some(in_flight)));
        assert_eq!(s.current(), None);
        assert!(!s.is_pinned(0));
        assert_eq!(drain(&mut s).len(), 2);
    }

    /// Two edits in a row: only the newest generation is traced, and at most
    /// two generations are ever pinned.
    #[test]
    fn repeated_edits_pin_at_most_two_generations() {
        let mut s = Schedule::new(4);
        s.start_next();
        s.publish(EditPolicy::Finish);
        s.publish(EditPolicy::Finish);
        let pinned = (0..=s.latest()).filter(|&g| s.is_pinned(g)).count();
        assert_eq!(pinned, 2);
        s.complete_current();
        assert!(drain(&mut s).iter().all(|a| a.generation == 2));
        // Publishing while idle queues everything again.
        assert!(s.is_done());
        s.publish(EditPolicy::Cancel);
        assert_eq!(drain(&mut s).len(), 4);
    }

    // Value: protects=a Cancel edit after a Finish edit cancels the batch still running on the oldest generation and releases both older ones; fails_when=publish(Cancel) ignores a batch on a superseded generation or leaves a generation pinned; why_new=Cancel was only published with the latest generation in flight; seam=none; no_claim=the GPU cancel pass
    #[test]
    fn cancel_after_finish_cancels_the_superseded_batch() {
        let mut s = Schedule::new(3);
        let in_flight = s.start_next().unwrap();
        s.publish(EditPolicy::Finish);
        let (generation, cancelled) = s.publish(EditPolicy::Cancel);
        assert_eq!((generation, cancelled), (2, Some(in_flight)));
        assert_eq!(s.current(), None);
        assert!(!s.is_pinned(0) && !s.is_pinned(1) && s.is_pinned(2));
        assert!(drain(&mut s).iter().all(|a| a.generation == 2));
    }

    // Value: protects=a Finish edit while idle queues every batch on the new generation and releases the old one; fails_when=an idle publish keeps the old generation pinned or skips batches; why_new=Finish was only published with a batch in flight; seam=none; no_claim=the GPU work
    #[test]
    fn finish_publish_while_idle_requeues_every_batch() {
        let mut s = Schedule::new(3);
        drain(&mut s);
        assert_eq!(s.complete_current(), None, "nothing in flight");
        let (generation, cancelled) = s.publish(EditPolicy::Finish);
        assert_eq!((generation, cancelled), (1, None));
        assert!(!s.is_pinned(0) && s.is_pinned(1) && !s.is_done());
        let order: Vec<_> = drain(&mut s)
            .iter()
            .map(|a| (a.batch, a.generation))
            .collect();
        assert_eq!(order, vec![(0, 1), (1, 1), (2, 1)]);
    }

    #[test]
    fn requeue_traces_every_batch_again_on_the_latest_generation() {
        let mut s = Schedule::new(2);
        let first = drain(&mut s);
        assert!(s.is_done());
        s.requeue();
        assert!(!s.is_done());
        let again = drain(&mut s);
        assert_eq!(again, first);
        assert_eq!(s.latest(), 0);
    }
}
