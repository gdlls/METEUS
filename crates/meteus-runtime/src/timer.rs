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

/// How late an OS sleep may end: with 1 ms timers on Windows about that, elsewhere the timer
/// slack (50 µs on Linux) and the wake-up.
const OVERSLEEP: Duration = if cfg!(windows) {
    Duration::from_millis(1)
} else {
    Duration::from_micros(80)
};

/// Sleeps until `deadline`: OS sleep for most of it, then a short spin. The part that is not
/// slept costs CPU for every tick of every instance, so it is only as long as the OS needs.
pub fn sleep_until(deadline: Instant) {
    const SPIN: Duration = if cfg!(windows) {
        Duration::from_micros(200)
    } else {
        Duration::from_micros(20)
    };
    loop {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let left = deadline - now;
        if left > SPIN + OVERSLEEP {
            std::thread::sleep(left - SPIN - OVERSLEEP);
        } else if left > SPIN {
            std::thread::yield_now();
        } else {
            std::hint::spin_loop();
        }
    }
}
