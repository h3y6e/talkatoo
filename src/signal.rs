use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

pub use signal_hook::consts::SIGPIPE;
use signal_hook::consts::{SIGINT, SIGTERM};

use crate::error::{Code, Error, Result};

static RECEIVED: OnceLock<Arc<AtomicUsize>> = OnceLock::new();

pub fn listen() -> Result<()> {
    let received = RECEIVED.get_or_init(Default::default);
    let repeated = Arc::new(AtomicBool::new(false));
    for signal in [SIGINT, SIGTERM] {
        signal_hook::flag::register_conditional_default(signal, Arc::clone(&repeated))
            .and_then(|_| signal_hook::flag::register(signal, Arc::clone(&repeated)))
            .and_then(|_| {
                signal_hook::flag::register_usize(signal, Arc::clone(received), signal as usize)
            })
            .map_err(|cause| Error::unexpected("cannot handle signals", cause))?;
    }
    Ok(())
}

pub fn check() -> Result<()> {
    match RECEIVED.get().map_or(0, |r| r.load(Ordering::Relaxed)) {
        0 => Ok(()),
        signal => {
            let mut error = Error::new(Code::Interrupted, "interrupted");
            error.signal = Some(signal as i32);
            Err(error)
        }
    }
}

pub fn reraise(signal: i32) {
    let _ = signal_hook::low_level::emulate_default_handler(signal);
}
