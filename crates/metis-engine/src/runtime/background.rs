use super::*;

impl Session {
    pub(super) fn drain_background_jobs(
        ctx: &rquickjs::Ctx<'_>,
        yield_at: Instant,
        remaining: &mut usize,
    ) -> Result<bool> {
        while *remaining > 0 && Instant::now() < yield_at {
            if !jobs::step(ctx)? {
                return Ok(true);
            }
            *remaining -= 1;
        }
        Ok(false)
    }
    pub(super) fn run_background_callbacks(
        bridge: &rquickjs::Object<'_>,
        milliseconds: u32,
        yield_at: Instant,
        deadline: &Cell<Instant>,
        mut checkpoint: impl FnMut() -> Result<bool>,
    ) -> Result<()> {
        fn check<T>(
            deadline: &Cell<Instant>,
            result: rquickjs::Result<T>,
            phase: &'static str,
        ) -> Result<T> {
            if cpu_budget::overdue(deadline) {
                bail!("JavaScript execution deadline exceeded ({phase} callback deadline)");
            }
            result.context(phase)
        }
        let start: rquickjs::Function = bridge.get("startTimerTurn")?;
        let run: rquickjs::Function = bridge.get("runDueTimer")?;
        check(deadline, start.call::<_, ()>((milliseconds,)), "timer")?;
        for _ in 0..8 {
            if Instant::now() >= yield_at {
                break;
            }
            if !check(deadline, run.call::<_, bool>(()), "timer")? {
                break;
            }
            if !checkpoint()? {
                return Ok(());
            }
        }
        if Instant::now() < yield_at {
            let start: rquickjs::Function = bridge.get("startFrame")?;
            let run: rquickjs::Function = bridge.get("runFrameCallback")?;
            let mut more = check(deadline, start.call::<_, bool>(()), "animation frame")?;
            // Observer callbacks in startFrame and each animation callback
            // can queue jobs that cancel a sibling or mutate its inputs.
            // Keep the frame's timestamp and cursor when a checkpoint yields.
            if !checkpoint()? {
                return Ok(());
            }
            while more && Instant::now() < yield_at {
                more = check(deadline, run.call::<_, bool>(()), "animation frame")?;
                if !checkpoint()? {
                    return Ok(());
                }
            }
        }
        for (name, phase) in [
            ("runStorageTask", "storage"),
            ("runMessageTask", "message"),
            ("runHistoryTask", "history"),
        ] {
            if Instant::now() >= yield_at {
                break;
            }
            check(
                deadline,
                bridge
                    .get::<_, rquickjs::Function>(name)
                    .and_then(|task| task.call::<_, ()>(())),
                phase,
            )?;
            if !checkpoint()? {
                return Ok(());
            }
        }
        // Database requests are short and come in long rows, so one turn runs several. The
        // page's promise jobs run after each, while its transaction is still open.
        let database: rquickjs::Function = bridge.get("runDatabaseTask")?;
        for _ in 0..64 {
            if Instant::now() >= yield_at
                || !check(deadline, database.call::<_, bool>(()), "database")?
                || !checkpoint()?
            {
                break;
            }
        }
        Ok(())
    }
    pub fn tick(&mut self, milliseconds: u32) -> Result<()> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.ticks_run = self.ticks_run.saturating_add(1);
        self.turn(milliseconds)
    }
    /// Whether another turn at this time would find work: a due timer, a message or a promise
    /// job. Animation frames are left to the next tick, or an animation would never rest.
    fn ready(&self, milliseconds: u32) -> Result<bool> {
        if self._runtime.is_job_pending() {
            return Ok(true);
        }
        self.reset_deadline();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let ready: rquickjs::Function = bridge.get("ready")?;
            Ok(ready.call::<_, bool>((milliseconds,))?)
        })
    }
    /// A tick, and more turns for as long as work is due and `slice` lasts. One turn runs few
    /// callbacks, so schedulers that pass themselves message after message, or long promise
    /// chains, would otherwise wait for the next tick at every step. `clock` is the page's time.
    pub fn tick_for(&mut self, clock: impl Fn() -> u32, slice: Duration) -> Result<()> {
        let began = Instant::now();
        self.tick(clock())?;
        while began.elapsed() < slice && self.ready(clock())? {
            self.turn(clock())?;
        }
        Ok(())
    }
    /// One round of the event loop, bounded in callbacks, jobs and time.
    fn turn(&mut self, milliseconds: u32) -> Result<()> {
        let allowance = tick_allowance(
            self.ticks_run.saturating_sub(1),
            self.startup_tick_budget,
            self.budget,
        );
        if allowance > self.budget {
            cpu_budget::arm(&self.deadline, allowance);
        } else {
            self.reset_deadline();
        }
        let yield_at = self.deadline.get() - allowance / 2;
        self.rearm_collection();
        let resume_checkpoint = self._runtime.is_job_pending();
        let mut heap_pressure = false;
        let result = self.context.with(|ctx| -> Result<()> {
            let result = (|| -> Result<()> {
                let bridge = self
                    .bridge
                    .clone()
                    .restore(&ctx)
                    .context("runtime bridge")?;
                let mut remaining_jobs = 32;
                let mut checkpoint = || {
                    let drained = Self::drain_background_jobs(&ctx, yield_at, &mut remaining_jobs);
                    Self::ensure_budget(&self.deadline)
                        .context("JavaScript execution deadline exceeded (microtask deadline)")?;
                    drained
                };
                if resume_checkpoint {
                    // A pending checkpoint belongs to the previous task. Advance
                    // the clock for jobs without starting another callback.
                    bridge
                        .get::<_, rquickjs::Function>("startTimerTurn")?
                        .call::<_, ()>((milliseconds,))?;
                } else {
                    Self::run_background_callbacks(
                        &bridge,
                        milliseconds,
                        yield_at,
                        &self.deadline,
                        &mut checkpoint,
                    )?;
                }
                // Do not start another job late in this tick. A job that does
                // start still runs under the original hard execution deadline.
                let jobs_drained = checkpoint()?;
                if jobs_drained
                    && Instant::now() < yield_at
                    && !self.promise_rejections.borrow().is_empty()
                {
                    let notify: rquickjs::Function = bridge
                        .get("promiseRejection")
                        .context("Promise rejection bridge")?;
                    // A handler may reject or handle a promise while being called.
                    // Remove one event before calling it and release the Rust borrow.
                    let count = self.promise_rejections.borrow().len();
                    for _ in 0..count {
                        if Instant::now() >= yield_at {
                            break;
                        }
                        let event = {
                            let mut pending = self.promise_rejections.borrow_mut();
                            (!pending.is_empty()).then(|| pending.remove(0))
                        };
                        let Some((promise, reason, handled)) = event else {
                            break;
                        };
                        notify
                            .call::<_, ()>((promise.restore(&ctx)?, reason.restore(&ctx)?, handled))
                            .context("Promise rejection dispatch")?;
                    }
                    Self::ensure_budget(&self.deadline)
                        .context("Promise rejection event deadline")?;
                }
                Self::drain_errors(&bridge, &mut self.warnings, &mut self.console)
                    .context("diagnostic collection")?;
                Ok(())
            })();
            if let Err(error) = &result {
                match error.downcast_ref::<rquickjs::Error>() {
                    Some(error) => heap_pressure = Self::is_heap_pressure(&ctx, error),
                    None => {
                        ctx.catch();
                    }
                }
            }
            result
        });
        if result.is_ok() {
            self.background_heap_recovered = false;
        } else if heap_pressure {
            self.heap_failure.set(true);
            if !self.background_heap_recovered {
                return self.recover_heap();
            }
        }
        result
    }
    /// A callback may already have changed the DOM. Never re-run it during
    /// recovery; the next tick can continue pending work.
    pub(super) fn recover_heap(&mut self) -> Result<()> {
        self.background_heap_recovered = true;
        self._runtime.run_gc();
        Self::ensure_budget(&self.deadline).context("Background heap recovery deadline")?;
        let warning = "JavaScript background heap pressure; deferred remaining tasks";
        if self.warnings.len() < 100 && !self.warnings.iter().any(|entry| entry == warning) {
            self.warnings.push(warning.into());
        }
        Ok(())
    }
    pub fn has_timers(&self) -> Result<bool> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        let jobs = self._runtime.is_job_pending() || !self.promise_rejections.borrow().is_empty();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let pending: rquickjs::Function = bridge.get("pending")?;
            Ok(jobs || self.graph.busy() || pending.call::<_, bool>(())?)
        })
    }
    /// What a thrown value says about itself, without running any code of the page.
    pub(super) fn thrown(error: &rquickjs::Value<'_>) -> String {
        error
            .as_exception()
            .and_then(|e| e.message())
            .or_else(|| error.as_string().and_then(|value| value.to_string().ok()))
            .unwrap_or_else(|| {
                if error.is_null() {
                    "threw null".into()
                } else if error.is_undefined() {
                    "threw undefined".into()
                } else {
                    "threw a value without an error message".into()
                }
            })
    }
    /// One bounded line of it.
    pub(super) fn failure_text(detail: &str) -> String {
        crate::engine::safe_text(detail)
            .replace(['\n', '\t'], " ")
            .chars()
            .take(180)
            .collect()
    }
    /// Where a script failed, for messages as bare as "not a function".
    pub(super) fn failure_place(error: &rquickjs::Value<'_>) -> String {
        error
            .as_exception()
            .and_then(|error| error.stack())
            .and_then(|stack| {
                let frame = stack
                    .lines()
                    .map(|line| line.trim().trim_start_matches("at "))
                    .find(|frame| !frame.is_empty() && !frame.ends_with("(native)"))?;
                let frame: String = crate::engine::safe_text(frame).chars().take(160).collect();
                Some(format!(" @ {frame}"))
            })
            .unwrap_or_default()
    }
    pub(super) fn is_heap_pressure(ctx: &rquickjs::Ctx<'_>, error: &rquickjs::Error) -> bool {
        if !matches!(error, rquickjs::Error::Exception) {
            return false;
        }
        let exception = ctx.catch();
        // QuickJS returns null when it cannot allocate its error object.
        exception.is_null()
            || exception
                .as_exception()
                .and_then(|error| error.message())
                .is_some_and(|message| message == "out of memory")
    }
}
