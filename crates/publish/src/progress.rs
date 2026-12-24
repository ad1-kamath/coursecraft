//! Publish progress and cancellation.
//!
//! A publish reports [`PublishProgress`] through an optional callback and polls an optional
//! cancel flag between files (and, for a video, between frames). The callback runs on the thread
//! that publishes, so a UI publishing on a worker thread forwards each report through a channel or
//! an `Arc<Mutex<_>>`.

use std::cell::Cell;

use crate::PublishError;

/// What a publish is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PublishPhase {
    /// Checking every media path and reading the files.
    Collecting,
    /// Re-encoding media at the course's output quality.
    Transcoding,
    /// Writing the zip.
    Writing,
    /// The package is complete.
    Done,
}

/// One progress report.
#[derive(Debug, Clone, PartialEq)]
pub struct PublishProgress {
    /// Files finished in this phase.
    pub done_files: usize,
    /// Files this phase handles: media files while collecting and transcoding, package files
    /// while writing.
    pub total_files: usize,
    /// The media `src` (or package path, while writing) being worked on.
    pub current: Option<String>,
    /// The phase.
    pub phase: PublishPhase,
    /// The whole publish, `0.0..=1.0`, weighted by bytes; never goes down.
    pub fraction: f32,
    /// This file was taken from the cache instead of being encoded.
    pub cached: bool,
}

/// Share of the zip in the whole publish, per byte, against one byte to re-encode. Zipping is
/// mostly a copy; re-encoding decodes and encodes every sample.
pub(crate) const ZIP_WEIGHT: f64 = 0.05;

/// Turns local progress into [`PublishProgress`] reports on a `lo..=hi` span of the whole.
pub(crate) struct Tracker<'a> {
    progress: Option<&'a dyn Fn(&PublishProgress)>,
    cancel: Option<&'a dyn Fn() -> bool>,
    lo: Cell<f32>,
    hi: Cell<f32>,
    last: Cell<f32>,
}

impl<'a> Tracker<'a> {
    pub(crate) fn new(
        progress: Option<&'a dyn Fn(&PublishProgress)>,
        cancel: Option<&'a dyn Fn() -> bool>,
    ) -> Self {
        Self {
            progress,
            cancel,
            lo: Cell::new(0.0),
            hi: Cell::new(1.0),
            last: Cell::new(0.0),
        }
    }

    /// Map later reports onto `lo..=hi` of the whole.
    pub(crate) fn set_span(&self, lo: f32, hi: f32) {
        let lo = clamp01(lo).max(self.last.get());
        self.lo.set(lo);
        self.hi.set(clamp01(hi).max(lo));
    }

    pub(crate) fn hi(&self) -> f32 {
        self.hi.get()
    }

    /// `Err(Cancelled)` once the cancel flag is up.
    pub(crate) fn check(&self) -> Result<(), PublishError> {
        if self.cancelled() {
            Err(PublishError::Cancelled)
        } else {
            Ok(())
        }
    }

    pub(crate) fn cancelled(&self) -> bool {
        self.cancel.is_some_and(|c| c())
    }

    pub(crate) fn cancel_fn(&self) -> Option<&'a dyn Fn() -> bool> {
        self.cancel
    }

    /// Report `local` (`0..=1` of the current span).
    pub(crate) fn report(
        &self,
        phase: PublishPhase,
        done_files: usize,
        total_files: usize,
        current: Option<&str>,
        local: f64,
    ) {
        self.report_inner(phase, done_files, total_files, current, local, false);
    }

    /// Report a file finished from the cache, with no encoding behind it.
    pub(crate) fn report_cached(
        &self,
        phase: PublishPhase,
        done_files: usize,
        total_files: usize,
        current: Option<&str>,
        local: f64,
    ) {
        self.report_inner(phase, done_files, total_files, current, local, true);
    }

    fn report_inner(
        &self,
        phase: PublishPhase,
        done_files: usize,
        total_files: usize,
        current: Option<&str>,
        local: f64,
        cached: bool,
    ) {
        let Some(progress) = self.progress else {
            return;
        };
        let local = if local.is_finite() {
            local.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (lo, hi) = (self.lo.get(), self.hi.get());
        let fraction = if phase == PublishPhase::Done {
            1.0
        } else {
            (lo + (hi - lo) * local as f32).max(self.last.get())
        };
        let fraction = clamp01(fraction);
        self.last.set(fraction);
        progress(&PublishProgress {
            done_files,
            total_files,
            current: current.map(str::to_owned),
            phase,
            fraction,
            cached,
        });
    }
}

fn clamp01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
