//! Instance scheduler (layer L3).
//!
//! Every instance is a single-threaded actor: it runs on at most one worker thread at a time,
//! so code inside an instance needs no locks, while different instances run in parallel.
//! Workers take work in deadline order (earliest first):
//!
//! * a **tick** every 50 ms (late ticks run back to back like vanilla; more than 2 s behind
//!   resynchronises),
//! * a **drain** as soon as possible after [`InstanceHandle::notify`] (packets arrived), so
//!   player actions are handled between ticks like Paper does.
//!
//! A panic inside an instance is caught; the instance is removed and the `on_panic` callback
//! runs (the server evacuates its players).

mod timer;

pub use timer::{enable_high_resolution_timers, sleep_until};

use parking_lot::{Condvar, Mutex};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Vanilla tick length.
pub const TICK: Duration = Duration::from_millis(50);
/// Queued input is handled for this long at a time, so a join storm in one instance neither
/// stops its ticks nor keeps a worker from the other instances.
const DRAIN_BUDGET: Duration = Duration::from_millis(20);
/// A drain this long delays the players of the instance noticeably.
const SLOW_DRAIN: Duration = Duration::from_millis(500);
/// How far behind an instance may fall before it skips ticks instead of catching up.
pub const MAX_BEHIND: Duration = Duration::from_secs(2);

/// What a scheduled instance does.
pub trait Runnable: Send + 'static {
    /// One game tick.
    fn tick(&mut self);
    /// Handle queued input (packets, messages). Called when notified and before each tick.
    fn drain(&mut self);
    /// Handles queued input for about `budget`. Returns whether some is left for another drain.
    fn drain_for(&mut self, budget: Duration) -> bool {
        let _ = budget;
        self.drain();
        false
    }
    /// The instance may be dropped (after it asked to stop).
    fn finished(&self) -> bool {
        false
    }
}

/// Identifies an instance in the scheduler.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceId(pub u64);

#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotState {
    /// In the heap with this deadline.
    Scheduled(Instant),
    /// A worker runs it; `notified` = run a drain again right after.
    Running {
        notified: bool,
    },
    Dead,
}

struct Slot {
    state: SlotState,
    next_tick: Instant,
    runnable: Option<Box<dyn Runnable>>,
}

/// Always-on metrics snapshot for a single running instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstanceStatsSnapshot {
    pub id: InstanceId,
    pub total_us: u64,
    pub ticks: u64,
    pub avg_us: u64,
    pub worst_us: u64,
    pub drains: u64,
}

/// Per-instance timing statistics (always-on metrics).
#[derive(Default)]
pub struct TickStats {
    /// Sum and count of tick durations in µs since start, and the worst one.
    pub total_us: AtomicU64,
    pub ticks: AtomicU64,
    pub worst_us: AtomicU64,
    pub drains: AtomicU64,
}

struct Entry {
    slot: Arc<Mutex<Slot>>,
    stats: Arc<TickStats>,
    id: InstanceId,
    /// `0` = idle/not running, `1` = abandoned by watchdog, `>= 2` = running since (µs + 2).
    state: AtomicU64,
}

type PanicHook = dyn Fn(InstanceId) + Send + Sync;

struct Shared {
    heap: Mutex<BinaryHeap<Reverse<(Instant, u64)>>>,
    wake: Condvar,
    entries: Mutex<std::collections::HashMap<u64, Arc<Entry>>>,
    next_id: AtomicU64,
    stop: AtomicBool,
    on_panic: Box<PanicHook>,
    epoch: Instant,
    workers: AtomicU64,
}

/// The worker pool.
#[derive(Clone)]
pub struct Scheduler {
    shared: Arc<Shared>,
}

/// Lets other threads wake an instance (e.g. the network reader after queueing a packet).
#[derive(Clone)]
pub struct InstanceHandle {
    shared: Arc<Shared>,
    entry: Arc<Entry>,
}

impl InstanceHandle {
    pub fn id(&self) -> InstanceId {
        self.entry.id
    }

    pub fn stats(&self) -> &TickStats {
        &self.entry.stats
    }

    /// Requests a drain as soon as possible.
    pub fn notify(&self) {
        let now = Instant::now();
        let mut slot = self.entry.slot.lock();
        match slot.state {
            SlotState::Scheduled(d) if d > now => {
                slot.state = SlotState::Scheduled(now);
                drop(slot);
                self.shared.heap.lock().push(Reverse((now, self.entry.id.0)));
                self.shared.wake.notify_one();
            }
            SlotState::Running { .. } => slot.state = SlotState::Running { notified: true },
            _ => {}
        }
    }
}

impl Scheduler {
    /// Starts `threads` workers. `on_panic` runs (on the worker) when an instance panics.
    pub fn start(threads: usize, on_panic: impl Fn(InstanceId) + Send + Sync + 'static) -> Self {
        let shared = Arc::new(Shared {
            heap: Mutex::new(BinaryHeap::new()),
            wake: Condvar::new(),
            entries: Mutex::new(Default::default()),
            next_id: AtomicU64::new(1),
            stop: AtomicBool::new(false),
            on_panic: Box::new(on_panic),
            epoch: Instant::now(),
            workers: AtomicU64::new(0),
        });
        for _ in 0..threads.max(1) {
            spawn_worker(&shared);
        }
        Self { shared }
    }

    /// Watches running instances: one whose drain or tick has run longer than `hang_after`
    /// is abandoned (`on_hang` runs once, on the watchdog thread), and a new worker replaces
    /// the stuck one. The abandoned instance is dropped if its run ever returns.
    pub fn start_watchdog(&self, hang_after: Duration, on_hang: impl Fn(InstanceId) + Send + Sync + 'static) {
        let s = self.shared.clone();
        std::thread::Builder::new()
            .name("sim-watchdog".into())
            .spawn(move || {
                while !s.stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(100));
                    let now = (s.epoch.elapsed().as_micros() as u64).saturating_add(2);
                    let entries: Vec<Arc<Entry>> = s.entries.lock().values().cloned().collect();
                    for e in entries {
                        let stamp = e.state.load(Ordering::Acquire);
                        if stamp >= 2
                            && now.saturating_sub(stamp) > hang_after.as_micros() as u64
                            && e.state
                                .compare_exchange(stamp, 1, Ordering::AcqRel, Ordering::Acquire)
                                .is_ok()
                        {
                            tracing::error!(
                                "instance {} has been running for over {hang_after:?}; abandoning it",
                                e.id.0
                            );
                            s.entries.lock().remove(&e.id.0);
                            spawn_worker(&s);
                            on_hang(e.id);
                        }
                    }
                }
            })
            .expect("spawn watchdog");
    }

    /// Adds an instance; its first tick runs immediately.
    pub fn spawn(&self, runnable: Box<dyn Runnable>) -> InstanceHandle {
        let id = InstanceId(self.shared.next_id.fetch_add(1, Ordering::Relaxed));
        let now = Instant::now();
        let entry = Arc::new(Entry {
            slot: Arc::new(Mutex::new(Slot {
                state: SlotState::Scheduled(now),
                next_tick: now,
                runnable: Some(runnable),
            })),
            stats: Arc::new(TickStats::default()),
            id,
            state: AtomicU64::new(0),
        });
        self.shared.entries.lock().insert(id.0, entry.clone());
        self.shared.heap.lock().push(Reverse((now, id.0)));
        self.shared.wake.notify_one();
        InstanceHandle {
            shared: self.shared.clone(),
            entry,
        }
    }

    pub fn instance_count(&self) -> usize {
        self.shared.entries.lock().len()
    }

    /// Returns a snapshot of always-on tick timing counters for every live instance.
    pub fn stats_snapshot(&self) -> Vec<InstanceStatsSnapshot> {
        let entries: Vec<Arc<Entry>> = self.shared.entries.lock().values().cloned().collect();
        let mut out: Vec<InstanceStatsSnapshot> = entries
            .into_iter()
            .map(|e| {
                let total_us = e.stats.total_us.load(Ordering::Relaxed);
                let ticks = e.stats.ticks.load(Ordering::Relaxed);
                let worst_us = e.stats.worst_us.load(Ordering::Relaxed);
                let drains = e.stats.drains.load(Ordering::Relaxed);
                let avg_us = total_us.checked_div(ticks).unwrap_or(0);
                InstanceStatsSnapshot {
                    id: e.id,
                    total_us,
                    ticks,
                    avg_us,
                    worst_us,
                    drains,
                }
            })
            .collect();
        out.sort_by_key(|s| s.id);
        out
    }

    /// Stops the workers after their current task.
    pub fn shutdown(&self) {
        let _heap = self.shared.heap.lock();
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.wake.notify_all();
    }
}

fn spawn_worker(shared: &Arc<Shared>) {
    let i = shared.workers.fetch_add(1, Ordering::Relaxed);
    let s = shared.clone();
    std::thread::Builder::new()
        .name(format!("sim-{i}"))
        .stack_size(16 * 1024 * 1024)
        .spawn(move || worker(s))
        .expect("spawn sim worker");
}

fn worker(s: Arc<Shared>) {
    while !s.stop.load(Ordering::Relaxed) {
        // Find the earliest entry; wait until it is due.
        let (deadline, id) = {
            let mut heap = s.heap.lock();
            loop {
                if s.stop.load(Ordering::Relaxed) {
                    return;
                }
                match heap.peek().copied() {
                    None => {
                        s.wake.wait(&mut heap);
                    }
                    Some(Reverse((d, id))) => {
                        let now = Instant::now();
                        if d <= now {
                            heap.pop();
                            break (d, id);
                        }
                        let wait = d - now;
                        if wait > Duration::from_millis(2) {
                            // Coarse wait; a newer earlier entry or notify wakes us.
                            s.wake.wait_for(&mut heap, wait - Duration::from_millis(1));
                        } else {
                            parking_lot::MutexGuard::unlocked(&mut heap, || sleep_until(d));
                        }
                    }
                }
            }
        };
        let Some(entry) = s.entries.lock().get(&id).cloned() else {
            continue;
        };
        let mut runnable = {
            let mut slot = entry.slot.lock();
            match slot.state {
                // Stale heap entry: the slot was rescheduled to another deadline.
                SlotState::Scheduled(d) if d == deadline => {}
                _ => continue,
            }
            slot.state = SlotState::Running { notified: false };
            match slot.runnable.take() {
                Some(r) => r,
                None => continue,
            }
        };

        let next_tick = entry.slot.lock().next_tick;
        let now = Instant::now();
        let stamp = (s.epoch.elapsed().as_micros() as u64).saturating_add(2);
        if entry
            .state
            .compare_exchange(0, stamp, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            entry.slot.lock().state = SlotState::Dead;
            s.entries.lock().remove(&id);
            drop(runnable);
            return;
        }
        let result = catch_unwind(AssertUnwindSafe(|| {
            let start = Instant::now();
            let more = runnable.drain_for(DRAIN_BUDGET);
            let took = start.elapsed();
            if took > SLOW_DRAIN {
                tracing::warn!("instance {id} spent {took:?} on received packets and joins");
            }
            entry.stats.drains.fetch_add(1, Ordering::Relaxed);
            let mut next = next_tick;
            if now >= next_tick {
                let start = Instant::now();
                runnable.tick();
                let us = start.elapsed().as_micros() as u64;
                entry.stats.total_us.fetch_add(us, Ordering::Relaxed);
                entry.stats.ticks.fetch_add(1, Ordering::Relaxed);
                entry.stats.worst_us.fetch_max(us, Ordering::Relaxed);
                next = next_tick + TICK;
                if Instant::now().saturating_duration_since(next) > MAX_BEHIND {
                    tracing::warn!("instance {id} fell more than {MAX_BEHIND:?} behind; resynchronising");
                    next = Instant::now() + TICK;
                }
            }
            let finished = runnable.finished();
            let leftover = if finished {
                drop(runnable);
                None
            } else {
                Some(runnable)
            };
            (next, leftover, more)
        }));

        if entry
            .state
            .compare_exchange(stamp, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            // The watchdog already removed this entry and moved its players away; this worker is surplus now.
            entry.slot.lock().state = SlotState::Dead;
            s.entries.lock().remove(&id);
            if let Ok((_, Some(r), _)) = result {
                let _ = catch_unwind(AssertUnwindSafe(move || drop(r)));
            }
            return;
        }
        match result {
            Ok((next, Some(runnable), more)) => {
                let mut slot = entry.slot.lock();
                slot.next_tick = next;
                let notified = more || matches!(slot.state, SlotState::Running { notified: true });
                let when = if notified { Instant::now() } else { next };
                slot.state = SlotState::Scheduled(when);
                slot.runnable = Some(runnable);
                drop(slot);
                s.heap.lock().push(Reverse((when, id)));
                s.wake.notify_one();
            }
            Ok((_, None, _)) => {
                entry.slot.lock().state = SlotState::Dead;
                s.entries.lock().remove(&id);
            }
            Err(_) => {
                tracing::error!("instance {id} panicked; removed");
                entry.slot.lock().state = SlotState::Dead;
                s.entries.lock().remove(&id);
                (s.on_panic)(InstanceId(id));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// Has far more input than one drain may handle.
    struct Flooded {
        left: Arc<AtomicUsize>,
        ticks: Arc<AtomicUsize>,
    }

    impl Runnable for Flooded {
        fn tick(&mut self) {
            self.ticks.fetch_add(1, Ordering::SeqCst);
        }
        fn drain(&mut self) {
            self.drain_for(Duration::MAX);
        }
        fn drain_for(&mut self, budget: Duration) -> bool {
            let start = Instant::now();
            while self.left.load(Ordering::SeqCst) > 0 {
                if start.elapsed() >= budget {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(2));
                self.left.fetch_sub(1, Ordering::SeqCst);
            }
            false
        }
    }

    #[test]
    fn a_flooded_instance_keeps_ticking_and_leaves_the_worker_to_others() {
        let s = Scheduler::start(1, |_| {});
        let left = Arc::new(AtomicUsize::new(400));
        let ticks = Arc::new(AtomicUsize::new(0));
        let other = Arc::new(AtomicUsize::new(0));
        s.spawn(Box::new(Flooded {
            left: left.clone(),
            ticks: ticks.clone(),
        }));
        s.spawn(Box::new(Counter {
            ticks: other.clone(),
            drains: Arc::new(AtomicUsize::new(0)),
            panic_at: None,
            stop_at: usize::MAX,
        }));
        while left.load(Ordering::SeqCst) > 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        // 800 ms of input: both ticked meanwhile, and nothing had to notify the rest of it.
        assert!(ticks.load(Ordering::SeqCst) >= 5);
        assert!(other.load(Ordering::SeqCst) >= 5);
        s.shutdown();
    }

    struct Counter {
        ticks: Arc<AtomicUsize>,
        drains: Arc<AtomicUsize>,
        panic_at: Option<usize>,
        stop_at: usize,
    }

    impl Runnable for Counter {
        fn tick(&mut self) {
            let n = self.ticks.fetch_add(1, Ordering::SeqCst) + 1;
            if Some(n) == self.panic_at {
                panic!("test panic");
            }
        }
        fn drain(&mut self) {
            self.drains.fetch_add(1, Ordering::SeqCst);
        }
        fn finished(&self) -> bool {
            self.ticks.load(Ordering::SeqCst) >= self.stop_at
        }
    }

    #[test]
    fn ticks_at_20_hz_and_drains_on_notify() {
        enable_high_resolution_timers();
        let sched = Scheduler::start(2, |_| {});
        let ticks = Arc::new(AtomicUsize::new(0));
        let drains = Arc::new(AtomicUsize::new(0));
        let h = sched.spawn(Box::new(Counter {
            ticks: ticks.clone(),
            drains: drains.clone(),
            panic_at: None,
            stop_at: usize::MAX,
        }));
        let start = Instant::now();
        std::thread::sleep(Duration::from_millis(500));
        for _ in 0..20 {
            h.notify();
            std::thread::sleep(Duration::from_millis(2));
        }
        let elapsed = start.elapsed().as_secs_f64();
        let t = ticks.load(Ordering::SeqCst) as f64;
        // 20 TPS within 15% (host noise allowed).
        assert!((t / elapsed - 20.0).abs() < 3.0, "{t} ticks in {elapsed:.2}s");
        // Notifies cause drains between ticks.
        assert!(drains.load(Ordering::SeqCst) as f64 > t + 10.0);
        sched.shutdown();
    }

    /// Ticks, some of which take long; drains whenever it is notified.
    struct Stalling {
        ticks: Arc<AtomicUsize>,
        stall: fn(usize) -> Duration,
    }
    impl Runnable for Stalling {
        fn tick(&mut self) {
            let n = self.ticks.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep((self.stall)(n));
        }
        fn drain(&mut self) {}
    }

    /// Packets (notifications) never add ticks, a short stall is caught up exactly, and a long
    /// one is skipped: ticks never run ahead of 20 per second of real time.
    #[test]
    fn ticks_never_run_ahead_of_real_time() {
        let sched = Scheduler::start(3, |_| {});
        let run = |stall: fn(usize) -> Duration| {
            let ticks = Arc::new(AtomicUsize::new(0));
            let runnable = Stalling {
                ticks: ticks.clone(),
                stall,
            };
            // Taken first, so host noise can only make the bound looser.
            let start = Instant::now();
            (sched.spawn(Box::new(runnable)), ticks, start)
        };
        let flooded = run(|_| Duration::ZERO);
        let caught_up = run(|n| Duration::from_millis(if n == 5 { 700 } else { 0 }));
        let skipped = run(|n| Duration::from_millis(if n == 5 { 2300 } else { 0 }));
        let due = |start: Instant| (start.elapsed().as_millis() / 50) as usize + 1;
        while flooded.2.elapsed() < Duration::from_millis(3500) {
            for (handle, ticks, start) in [&flooded, &caught_up, &skipped] {
                handle.notify();
                let n = ticks.load(Ordering::SeqCst);
                assert!(n <= due(*start), "{n} ticks, {} due", due(*start));
            }
            std::thread::sleep(Duration::from_micros(300));
        }
        let missing = |(_, ticks, start): &(InstanceHandle, Arc<AtomicUsize>, Instant)| {
            due(*start) - ticks.load(Ordering::SeqCst)
        };
        assert!(missing(&flooded) <= 4, "{}", missing(&flooded));
        assert!(missing(&caught_up) <= 4, "{}", missing(&caught_up));
        // About 2.3 s of ticks were dropped, not replayed.
        assert!(missing(&skipped) >= 40, "{}", missing(&skipped));
        sched.shutdown();
    }

    struct Sleeper;
    impl Runnable for Sleeper {
        fn tick(&mut self) {
            std::thread::sleep(Duration::from_millis(1500));
        }
        fn drain(&mut self) {}
    }

    #[test]
    fn watchdog_abandons_hung_instances() {
        let sched = Scheduler::start(1, |_| {});
        let hung = Arc::new(AtomicUsize::new(0));
        let h2 = hung.clone();
        sched.start_watchdog(Duration::from_millis(300), move |_| {
            h2.fetch_add(1, Ordering::SeqCst);
        });
        sched.spawn(Box::new(Sleeper));
        let healthy = Arc::new(AtomicUsize::new(0));
        sched.spawn(Box::new(Counter {
            ticks: healthy.clone(),
            drains: Arc::new(AtomicUsize::new(0)),
            panic_at: None,
            stop_at: 10,
        }));
        std::thread::sleep(Duration::from_millis(1200));
        // The only worker is stuck, yet the healthy instance finished on the replacement.
        assert_eq!(hung.load(Ordering::SeqCst), 1);
        assert_eq!(healthy.load(Ordering::SeqCst), 10);
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(
            sched.instance_count(),
            0,
            "the hung instance is dropped when it returns"
        );
        sched.shutdown();
    }

    #[test]
    fn panic_is_isolated() {
        let panicked = Arc::new(AtomicUsize::new(0));
        let p2 = panicked.clone();
        let sched = Scheduler::start(1, move |_| {
            p2.fetch_add(1, Ordering::SeqCst);
        });
        let healthy = Arc::new(AtomicUsize::new(0));
        sched.spawn(Box::new(Counter {
            ticks: Arc::new(AtomicUsize::new(0)),
            drains: Arc::new(AtomicUsize::new(0)),
            panic_at: Some(3),
            stop_at: usize::MAX,
        }));
        sched.spawn(Box::new(Counter {
            ticks: healthy.clone(),
            drains: Arc::new(AtomicUsize::new(0)),
            panic_at: None,
            stop_at: 10,
        }));
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(panicked.load(Ordering::SeqCst), 1);
        assert_eq!(healthy.load(Ordering::SeqCst), 10);
        assert_eq!(sched.instance_count(), 0);
        sched.shutdown();
    }
}
