//! Bounded QuickJS microtask checkpoints. No functions are installed into JS.
use anyhow::{bail, Result};
use rquickjs::{qjs, Ctx};
use std::{cell::Cell, time::Instant};

/// rquickjs 0.15 exposes only drain_jobs(), which runs until the queue is empty.
/// A page can continuously enqueue more work. Keep the per-turn count limit
/// and let the scheduler stop between jobs without resetting the CPU deadline.
pub(super) fn step(ctx: &Ctx<'_>) -> Result<bool> {
    let mut owner = std::ptr::null_mut();
    // SAFETY: Context::with holds the runtime lock and ctx keeps it alive.
    // QuickJS writes a borrowed context from this runtime to owner. Never
    // retain it or drop the context. Only the exception value is owned.
    unsafe {
        let runtime = qjs::JS_GetRuntime(ctx.as_raw().as_ptr());
        match qjs::JS_ExecutePendingJob(runtime, &mut owner) {
            0 => Ok(false),
            1 => Ok(true),
            _ => {
                if !owner.is_null() {
                    let exception = qjs::JS_GetException(owner);
                    qjs::JS_FreeValue(owner, exception);
                }
                bail!("QuickJS microtask failed");
            }
        }
    }
}

pub(super) fn checkpoint(ctx: &Ctx<'_>, deadline: &Cell<Instant>) -> Result<()> {
    // An interrupt also makes the QuickJS job fail. Report the deadline
    // first so callers can identify the phase that exhausted the budget.
    let outcome = run_batch(ctx);
    super::Session::ensure_budget(deadline)?;
    outcome
}

fn run_batch(ctx: &Ctx<'_>) -> Result<()> {
    for _ in 0..100 {
        if !step(ctx)? {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkpoint_yields_and_keeps_the_next_job() {
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        context.with(|ctx| {
            ctx.eval::<(), _>(
                "globalThis.n=0; for(let i=0;i<101;i++) Promise.resolve().then(()=>n++);",
            )
            .unwrap();
            run_batch(&ctx).unwrap();
            assert_eq!(ctx.eval::<i32, _>("n").unwrap(), 100);
            assert!(step(&ctx).unwrap());
            assert!(!step(&ctx).unwrap());
            assert_eq!(ctx.eval::<i32, _>("n").unwrap(), 101);
        });
    }

    #[test]
    fn failed_job_in_another_realm_does_not_leave_a_pending_exception() {
        let runtime = rquickjs::Runtime::new().unwrap();
        let main = rquickjs::Context::full(&runtime).unwrap();
        let frame = rquickjs::Context::full(&runtime).unwrap();
        frame.with(|ctx| {
            ctx.eval::<(), _>(
                "queueMicrotask(()=>{throw Error('failed')}); queueMicrotask(()=>globalThis.ok=true);",
            ).unwrap();
        });
        main.with(|ctx| {
            assert!(step(&ctx).is_err());
            assert!(step(&ctx).unwrap());
            assert!(!step(&ctx).unwrap());
        });
        frame.with(|ctx| {
            assert!(!ctx.has_exception());
            assert!(ctx.eval::<bool, _>("ok").unwrap());
        });
    }

    #[test]
    fn repeated_job_errors_are_consumed_and_the_queue_stays_usable() {
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        context.with(|ctx| {
            ctx.eval::<(), _>(
                "globalThis.done=0;
                 for (const reason of [null, undefined, 42, 'bad', new Error('job')]) {
                    queueMicrotask(()=>{throw reason});
                    queueMicrotask(()=>done++);
                 }",
            )
            .unwrap();
            for expected in 1..=5 {
                assert!(step(&ctx).is_err());
                assert!(!ctx.has_exception());
                assert!(step(&ctx).unwrap());
                assert_eq!(ctx.eval::<i32, _>("done").unwrap(), expected);
            }
            assert!(!step(&ctx).unwrap());
        });
    }
}
