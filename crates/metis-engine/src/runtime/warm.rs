use super::*;

/// A runtime with the built-in libraries already compiled, made before the document it will
/// serve is known. Nothing from a page goes in: the libraries are fixed build-time sources, and
/// the document's own data, limits check and scripts are admitted afterwards exactly as for a
/// cold start. It is used only when the limits that shaped it equal the document's.
pub(super) struct Warm {
    pub(super) build_dom: rquickjs::Persistent<rquickjs::Function<'static>>,
    /// Spare global objects for blank frames. Declared before their contexts.
    pub(super) frame_globals: Vec<rquickjs::Persistent<rquickjs::Object<'static>>>,
    pub(super) frames: Vec<rquickjs::Context>,
    pub(super) context: rquickjs::Context,
    pub(super) runtime: rquickjs::Runtime,
    pub(super) deadline: Rc<Cell<Instant>>,
    pub(super) promise_rejections: Rc<PromiseRejections>,
    pub(super) modules: Rc<modules::Shared>,
    pub(super) key: (crate::limits::ResourceMode, usize, u64),
}
/// Blank frames one document may open. A realm serves one element and is never reused.
const FRAME_REALMS: usize = 4;
pub(super) fn warm_key(
    limits: &crate::limits::Limits,
) -> (crate::limits::ResourceMode, usize, u64) {
    (
        limits.mode,
        limits.javascript_memory_mb,
        limits.javascript_timeout_ms,
    )
}
thread_local! {
    static WARM: RefCell<Option<Warm>> = const { RefCell::new(None) };
    #[cfg(test)]
    pub(super) static WARM_HITS: Cell<usize> = const { Cell::new(0) };
}
/// Compile the built-in libraries now so that the next document on this thread starts without
/// doing it. A second call replaces the first; a failure leaves nothing behind.
pub fn prepare(limits: &crate::limits::Limits) -> Result<()> {
    limits.validate()?;
    #[cfg(test)]
    let _test_vm = isolate_test_vm();
    let warm = Warm::new(limits, Rc::new(modules::Shared::default()))?;
    WARM.with(|slot| *slot.borrow_mut() = Some(warm));
    Ok(())
}
/// Drop a prepared runtime that no document will use, so that it does not hold its memory.
pub fn discard_prepared() {
    WARM.with(|slot| slot.borrow_mut().take());
}
/// The prepared runtime, if there is one made under the same limits. Anything else is dropped.
pub(super) fn take_warm(limits: &crate::limits::Limits) -> Option<Warm> {
    let warm = WARM.with(|slot| slot.borrow_mut().take())?;
    let hit = warm.key == warm_key(limits);
    #[cfg(test)]
    if hit {
        WARM_HITS.with(|hits| hits.set(hits.get() + 1));
    }
    hit.then_some(warm)
}
impl Warm {
    pub(super) fn new(
        limits: &crate::limits::Limits,
        modules: Rc<modules::Shared>,
    ) -> Result<Self> {
        let runtime = rquickjs::Runtime::new().context("JavaScript runtime allocation failed")?;
        let heap_limit = limits.javascript_memory_mb * 1024 * 1024;
        runtime.set_memory_limit(heap_limit);
        let promise_rejections = Rc::new(PromiseRejections::default());
        let tracker = Rc::downgrade(&promise_rejections);
        runtime.set_host_promise_rejection_tracker(Some(Box::new(
            move |ctx, promise, reason, handled| {
                let Some(rejections) = tracker.upgrade() else {
                    return;
                };
                let promise = rquickjs::Persistent::save(&ctx, promise);
                let mut pending = rejections.borrow_mut();
                if handled {
                    if let Some(index) = pending
                        .iter()
                        .position(|(queued, _, handled)| !*handled && *queued == promise)
                    {
                        pending.remove(index);
                        return;
                    }
                }
                if pending.len() < 64 {
                    pending.push((promise, rquickjs::Persistent::save(&ctx, reason), handled));
                }
            },
        )));
        // The stack ceiling, module loader and CPU interrupt belong to the runtime, not to a page.
        runtime.set_max_stack_size(limits.mode.javascript_stack_bytes());
        runtime.set_loader(ModuleResolver(modules.clone()), ModuleSet(modules.clone()));
        let deadline = Rc::new(Cell::new(Instant::now()));
        let budget = Duration::from_millis(limits.javascript_timeout_ms);
        cpu_budget::arm(&deadline, budget);
        let interrupt = deadline.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || cpu_budget::overdue(&interrupt))));
        let context =
            rquickjs::Context::full(&runtime).context("JavaScript context allocation failed")?;
        let build_dom = context.with(|ctx| -> Result<_> {
            let build_dom = bootstrap::install(&ctx, &deadline, budget)?;
            Ok(rquickjs::Persistent::save(&ctx, build_dom))
        })?;
        // Scripts read `iframe.contentWindow` synchronously and there is no native binding to
        // call back into, so the realms exist before the first script runs.
        let mut frames = Vec::with_capacity(FRAME_REALMS);
        let mut frame_globals = Vec::with_capacity(FRAME_REALMS);
        for _ in 0..FRAME_REALMS {
            let frame =
                rquickjs::Context::full(&runtime).context("Frame realm allocation failed")?;
            frame_globals.push(frame.with(|ctx| rquickjs::Persistent::save(&ctx, ctx.globals())));
            frames.push(frame);
        }
        Ok(Self {
            build_dom,
            frame_globals,
            frames,
            context,
            runtime,
            deadline,
            promise_rejections,
            modules,
            key: warm_key(limits),
        })
    }
}
