//! How far a reading is, and the wish to stop it.

use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Shared by the thread that reads and the one that shows it.
#[derive(Debug, Default)]
pub struct Watch {
    stopped: AtomicBool,
    all: AtomicU64,
    done: AtomicU64,
    rows: AtomicU64,
}

/// How far a pass over a file is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Bytes that were read.
    pub done: u64,
    /// Bytes of the file, or zero when nobody knows how much is left, as in a spreadsheet.
    pub all: u64,
    /// Rows that were read.
    pub rows: u64,
}

impl Watch {
    /// Stops the reading soon.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    /// True after [`Watch::stop`].
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    /// How far the present pass is. A file needs more than one.
    #[must_use]
    pub fn progress(&self) -> Progress {
        Progress {
            done: self.done.load(Ordering::Relaxed),
            all: self.all.load(Ordering::Relaxed),
            rows: self.rows.load(Ordering::Relaxed),
        }
    }

    /// Starts a pass.
    pub(crate) fn begin(&self, all: u64) {
        self.done.store(0, Ordering::Relaxed);
        self.rows.store(0, Ordering::Relaxed);
        self.all.store(all, Ordering::Relaxed);
    }

    pub(crate) fn row(&self) {
        self.rows.fetch_add(1, Ordering::Relaxed);
    }
}

/// An input that says how far it is, and that fails when the person stops it.
pub(crate) struct Watched<R> {
    input: R,
    watch: Arc<Watch>,
}

impl<R> Watched<R> {
    pub(crate) const fn new(input: R, watch: Arc<Watch>) -> Self {
        Self { input, watch }
    }
}

impl<R: Read> Read for Watched<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.watch.is_stopped() {
            return Err(io::Error::other("stopped"));
        }
        let read = self.input.read(buffer)?;
        self.watch.done.fetch_add(read as u64, Ordering::Relaxed);
        Ok(read)
    }
}
