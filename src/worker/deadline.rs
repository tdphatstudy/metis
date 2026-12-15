//! Expanded-mode deadline accounting for the sandbox and its renderer.
use crate::protocol::Reply;
use anyhow::{bail, Result};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

/// With a PID namespace the spawned process supervises an init process which
/// supervises the renderer. Count the whole chain, including during startup.
/// Unexpected fan-out, depth or missing procfs entries disable extensions.
fn process_cpu(mut pid: u32) -> Option<Duration> {
    // SAFETY: sysconf has no preconditions.
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if hz <= 0 {
        return None;
    }
    let mut ticks = 0u64;
    for _ in 0..3 {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
        // Fields 14 and 15 after the parenthesized command name.
        ticks = ticks.checked_add(fields.nth(11)?.parse().ok()?)?;
        ticks = ticks.checked_add(fields.next()?.parse().ok()?)?;
        let children = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).ok()?;
        let mut children = children.split_whitespace();
        let Some(child) = children.next() else {
            return Duration::try_from_secs_f64(ticks as f64 / hz as f64).ok();
        };
        if children.next().is_some() {
            return None;
        }
        pid = child.parse().ok()?;
    }
    None
}

pub(super) fn wait_for_reply(
    replies: &mpsc::Receiver<Result<Reply>>,
    pid: u32,
    wall: Duration,
    cpu_budget: Duration,
) -> Result<Result<Reply>> {
    let start = Instant::now();
    let cpu_start = process_cpu(pid);
    let mut last = cpu_start;
    let mut deadline = start + wall;
    loop {
        match replies.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(reply) => return Ok(reply),
            Err(mpsc::RecvTimeoutError::Disconnected) => bail!("Renderer closed IPC stream"),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Extend only while the worker keeps making CPU progress (at
                // least one clock tick since the last check) and has not used
                // up its budget. A starved but working process still counts;
                // an idle or stuck one does not.
                let now = process_cpu(pid);
                let progressed = match (now, last) {
                    (Some(now), Some(last)) => {
                        now.saturating_sub(last) >= Duration::from_millis(10)
                    }
                    _ => false,
                };
                let used = now
                    .zip(cpu_start)
                    .map(|(now, before)| now.saturating_sub(before));
                last = now.or(last);
                let busy = progressed && used.is_some_and(|used| used < cpu_budget);
                if start.elapsed() >= wall * 3 || !busy {
                    bail!("Renderer response deadline exceeded");
                }
                deadline = (Instant::now() + Duration::from_millis(100)).min(start + wall * 3);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn reply() -> Reply {
        serde_json::from_str(r#"{"id":1,"prevented":false}"#).expect("minimal reply")
    }
    /// Kills the child even when an assertion panics, so a failing test cannot
    /// leave a spinning process holding the harness' pipes open.
    struct Reaped(std::process::Child);
    impl Reaped {
        fn id(&self) -> u32 {
            self.0.id()
        }
    }
    impl Drop for Reaped {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    fn spinner() -> Reaped {
        Reaped(
            std::process::Command::new("sh")
                .args(["-c", "while :; do :; done"])
                .spawn()
                .expect("spawn busy child"),
        )
    }
    fn sleeper() -> Reaped {
        Reaped(
            std::process::Command::new("sleep")
                .arg("30")
                .spawn()
                .expect("spawn idle child"),
        )
    }
    #[test]
    fn an_idle_worker_fails_at_the_wall_deadline() {
        let child = sleeper();
        let (_keep, replies) = mpsc::sync_channel::<Result<Reply>>(1);
        let start = Instant::now();
        let error = wait_for_reply(
            &replies,
            child.id(),
            Duration::from_millis(300),
            Duration::from_secs(5),
        )
        .err()
        .expect("deadline");
        assert!(error.to_string().contains("deadline exceeded"));
        assert!(start.elapsed() < Duration::from_millis(900));
    }
    #[test]
    fn a_busy_worker_gets_extensions_but_never_beyond_three_times_the_deadline() {
        let child = spinner();
        let (_keep, replies) = mpsc::sync_channel::<Result<Reply>>(1);
        let start = Instant::now();
        let error = wait_for_reply(
            &replies,
            child.id(),
            Duration::from_millis(300),
            Duration::from_secs(60),
        )
        .err()
        .expect("ceiling");
        assert!(error.to_string().contains("deadline exceeded"));
        let took = start.elapsed();
        assert!(
            took >= Duration::from_millis(850) && took < Duration::from_millis(2500),
            "{took:?}"
        );
    }
    #[test]
    fn a_busy_worker_replying_after_the_wall_deadline_still_succeeds() {
        let child = spinner();
        let (send, replies) = mpsc::sync_channel::<Result<Reply>>(1);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            let _ = send.send(Ok(reply()));
        });
        let got = wait_for_reply(
            &replies,
            child.id(),
            Duration::from_millis(300),
            Duration::from_secs(60),
        )
        .expect("extended");
        assert_eq!(got.expect("reply").id, 1);
    }
    #[test]
    fn an_unreadable_cpu_clock_fails_closed_at_the_wall_deadline() {
        let (_keep, replies) = mpsc::sync_channel::<Result<Reply>>(1);
        let start = Instant::now();
        // PID 0 has no /proc entry, so no extension may be granted.
        assert!(wait_for_reply(
            &replies,
            0,
            Duration::from_millis(300),
            Duration::from_secs(5)
        )
        .is_err());
        assert!(start.elapsed() < Duration::from_millis(900));
    }
    #[test]
    fn cpu_budget_exhaustion_stops_extensions_even_if_busy() {
        let child = spinner();
        let (_keep, replies) = mpsc::sync_channel::<Result<Reply>>(1);
        let start = Instant::now();
        assert!(wait_for_reply(
            &replies,
            child.id(),
            Duration::from_millis(300),
            Duration::ZERO
        )
        .is_err());
        assert!(start.elapsed() < Duration::from_millis(850));
    }
}
