//! Termination requests. A handler only records the signal; the event loops notice it and
//! leave through the ordinary path, which gives the terminal back.
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, OnceLock,
};

static RECEIVED: OnceLock<Arc<AtomicUsize>> = OnceLock::new();

pub fn install() -> std::io::Result<()> {
    let received = RECEIVED.get_or_init(Default::default);
    let again = Arc::new(AtomicBool::new(false));
    for signal in [SIGHUP, SIGINT, SIGTERM] {
        // A second request ends the process at once, in case the loop is stuck.
        signal_hook::flag::register_conditional_shutdown(signal, 128 + signal, again.clone())?;
        signal_hook::flag::register(signal, again.clone())?;
        signal_hook::flag::register_usize(signal, received.clone(), signal as usize)?;
    }
    Ok(())
}
/// The signal that asked Metis to end, if any.
pub fn received() -> Option<i32> {
    match RECEIVED.get()?.load(Ordering::Relaxed) {
        0 => None,
        signal => Some(signal as i32),
    }
}
