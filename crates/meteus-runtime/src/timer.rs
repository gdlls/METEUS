//! Precise sleeping. Windows' default timer resolution is 15.6 ms, which would make 50 ms
//! ticks jitter badly, so the process raises it to 1 ms and spins the last stretch.

use std::time::{Duration, Instant};

/// Raises the system timer resolution to 1 ms (Windows) for the life of the process.
pub fn enable_high_resolution_timers() {
    #[cfg(windows)]
    {
        use std::sync::Once;
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            // SAFETY: plain Win32 call with a constant argument.
            unsafe {
                windows_sys::Win32::Media::timeBeginPeriod(1);
            }
        });
    }
}

/// Sleeps until `deadline`: OS sleep for most of it, then a short spin (~200 µs).
pub fn sleep_until(deadline: Instant) {
    const SPIN: Duration = Duration::from_micros(200);
    loop {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let left = deadline - now;
        if left > SPIN + Duration::from_millis(1) {
            std::thread::sleep(left - SPIN - Duration::from_millis(1));
        } else if left > SPIN {
            std::thread::yield_now();
        } else {
            std::hint::spin_loop();
        }
    }
}
