//! `metis --dump --trace`: where a load spent its time, on standard error.
use std::{sync::OnceLock, time::Instant};

static START: OnceLock<Instant> = OnceLock::new();

pub fn enable() {
    let _ = START.set(Instant::now());
}

pub fn enabled() -> bool {
    START.get().is_some()
}

/// One line, stamped with the time since `enable`. Page text reaches these lines,
/// so control characters never reach the terminal.
pub fn line(message: impl FnOnce() -> String) {
    if let Some(start) = START.get() {
        let message: String = message()
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(1000)
            .collect();
        eprintln!("trace {:>6} ms  {message}", start.elapsed().as_millis());
    }
}
