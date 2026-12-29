use std::sync::atomic::{AtomicBool, Ordering};

// Single-use wrapper. Once the child has exited, interrupts can stop
// post-processing without replacing the child's exit status.
static POST_RUN: AtomicBool = AtomicBool::new(false);
static CANCELLED: AtomicBool = AtomicBool::new(false);

pub fn start_post_run() {
    POST_RUN.store(true, Ordering::Relaxed);
}

pub fn cancelled() -> bool {
    CANCELLED.load(Ordering::Relaxed)
}

fn cancel_post_run() -> bool {
    if !POST_RUN.load(Ordering::Relaxed) {
        return false;
    }
    CANCELLED.store(true, Ordering::Relaxed);
    true
}

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;
