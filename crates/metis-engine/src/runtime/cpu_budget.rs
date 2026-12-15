//! JavaScript deadlines measured in the worker thread's own CPU time.
//!
//! A wall-clock deadline punishes the page for time the scheduler gave to other
//! processes: a page that needs 0.6 s of CPU failed with "deadline exceeded" on a
//! busy two-core machine. Runaway scripts still burn CPU, so they hit the same
//! budget. Wall time stays as the cheap first check and as a hard ceiling of
//! six budgets, and an unreadable CPU clock fails closed to wall time.
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
struct Arm {
    cpu_ns: u64,
    budget: Duration,
    started: Instant,
}

thread_local! {
    static ARM: Cell<Option<Arm>> = const { Cell::new(None) };
}

/// A thread that gets a third of a core still finishes inside the ceiling; one that is starved
/// harder than that is not making progress worth waiting for.
const WALL_CEILING_FACTOR: u32 = 6;
const EXTENSION_STEP: Duration = Duration::from_millis(100);

fn thread_cpu_ns() -> Option<u64> {
    // clock_gettime is already allowed after seccomp. Opening procfs is not.
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: time is writable and lives for the entire call.
    if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time) } != 0 {
        return None;
    }
    u64::try_from(time.tv_sec)
        .ok()?
        .checked_mul(1_000_000_000)?
        .checked_add(u64::try_from(time.tv_nsec).ok()?)
}

/// Starts a new budget: the wall deadline is one budget away and CPU use is
/// counted from now.
pub fn arm(deadline: &Cell<Instant>, budget: Duration) {
    let now = Instant::now();
    deadline.set(now + budget);
    ARM.with(|arm| {
        arm.set(thread_cpu_ns().map(|cpu_ns| Arm {
            cpu_ns,
            budget,
            started: now,
        }));
    });
}

/// True when the budget is spent. Past the wall deadline, unused CPU budget
/// moves the deadline forward in small steps instead of failing.
pub fn overdue(deadline: &Cell<Instant>) -> bool {
    let now = Instant::now();
    if now <= deadline.get() {
        return false;
    }
    let Some(arm) = ARM.with(Cell::get) else {
        return true;
    };
    if now.duration_since(arm.started) > arm.budget * WALL_CEILING_FACTOR {
        return true;
    }
    let Some(cpu) = thread_cpu_ns() else {
        return true;
    };
    let used = Duration::from_nanos(cpu.saturating_sub(arm.cpu_ns));
    if used >= arm.budget {
        return true;
    }
    let extension = (arm.budget - used).min(EXTENSION_STEP);
    deadline.set(
        (now + extension.max(Duration::from_millis(1)))
            .min(arm.started + arm.budget * WALL_CEILING_FACTOR),
    );
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Burns `duration` of this thread's own CPU time, however contended the
    /// host is: wall-clock spinning under-counts when the thread is descheduled.
    fn spin(duration: Duration) {
        let start = thread_cpu_ns().expect("thread CPU clock");
        while thread_cpu_ns().expect("thread CPU clock") - start < duration.as_nanos() as u64 {
            std::hint::black_box(0);
        }
    }

    #[test]
    fn waiting_does_not_spend_the_budget_but_computing_does() {
        let deadline = Cell::new(Instant::now());
        arm(&deadline, Duration::from_millis(100));
        std::thread::sleep(Duration::from_millis(130));
        assert!(!overdue(&deadline), "descheduled time is free");
        spin(Duration::from_millis(150));
        assert!(overdue(&deadline), "CPU time past the budget fails");
    }

    #[test]
    fn wall_time_has_a_hard_ceiling() {
        let deadline = Cell::new(Instant::now());
        arm(&deadline, Duration::from_millis(20));
        std::thread::sleep(Duration::from_millis(150));
        assert!(overdue(&deadline), "six budgets of wall time is the limit");
    }

    #[test]
    fn an_unarmed_thread_fails_closed() {
        std::thread::spawn(|| {
            let deadline = Cell::new(Instant::now() - Duration::from_millis(1));
            assert!(overdue(&deadline));
        })
        .join()
        .unwrap();
    }
}
