//! Compile only the browser's built-in libraries before exposing document data.
//! No page sources, attributes, URLs, or asynchronous page jobs are admitted here.
use super::{cpu_budget, fragment_parser, url_parser, Session};
use anyhow::{Context, Result};
use std::{
    cell::Cell,
    collections::BTreeMap,
    time::{Duration, Instant},
};

pub(super) fn install<'js>(
    ctx: &rquickjs::Ctx<'js>,
    deadline: &Cell<Instant>,
    budget: Duration,
) -> Result<rquickjs::Function<'js>> {
    let parser_bootstrap = fragment_parser::install(ctx.clone());
    if parser_bootstrap.is_err() {
        ctx.catch();
    }
    Session::ensure_budget(deadline).context("HTML fragment parser bootstrap failed")?;
    parser_bootstrap.context("HTML fragment parser bootstrap failed")?;
    // Only these fixed build-time sources may start a new operation. The
    // broker still bounds the entire request, including trusted setup.
    cpu_budget::arm(deadline, budget);
    url_parser::install(ctx.clone()).context("URL parser bootstrap failed")?;
    Session::ensure_budget(deadline).context("URL parser bootstrap failed")?;

    cpu_budget::arm(deadline, budget);
    let fragments: rquickjs::Function = ctx.eval(include_str!("html_fragments.js"))?;
    ctx.globals().set("__metisHTMLFragmentFactory", fragments)?;
    let canvas: rquickjs::Function = ctx.eval(include_str!("canvas.js"))?;
    ctx.globals().set("__metisCanvasFactory", canvas)?;
    let named_colors: BTreeMap<_, _> = cssparser::color::all_named_colors().collect();
    ctx.globals()
        .set("__metisCanvasColors", serde_json::to_string(&named_colors)?)?;
    let elements: rquickjs::Function = ctx.eval(include_str!("html_elements.js"))?;
    ctx.globals().set("__metisHTMLElementFactory", elements)?;
    let shadow: rquickjs::Function = ctx.eval(include_str!("shadow.js"))?;
    ctx.globals().set("__metisShadowFactory", shadow)?;
    let popover: rquickjs::Function = ctx.eval(include_str!("popover.js"))?;
    ctx.globals().set("__metisPopoverFactory", popover)?;
    let custom_elements: rquickjs::Function = ctx.eval(include_str!("custom_elements.js"))?;
    ctx.globals()
        .set("__metisCustomElementsFactory", custom_elements)?;
    let media: rquickjs::Function = ctx.eval(include_str!("media_queries.js"))?;
    ctx.globals().set("__metisMediaFactory", media)?;
    let scheduling: rquickjs::Function = ctx.eval(include_str!("scheduling.js"))?;
    ctx.globals().set("__metisSchedulingFactory", scheduling)?;
    let timeline: rquickjs::Function = ctx.eval(include_str!("performance.js"))?;
    ctx.globals().set("__metisTimelineFactory", timeline)?;
    let selection: rquickjs::Function = ctx.eval(include_str!("selection.js"))?;
    ctx.globals().set("__metisSelectionFactory", selection)?;
    let idb: rquickjs::Function = ctx.eval(include_str!("indexeddb.js"))?;
    ctx.globals().set("__metisIdb", idb)?;
    let storage: rquickjs::Function = ctx.eval(include_str!("storage.js"))?;
    ctx.globals().set("__metisStorage", storage)?;
    let cookies: rquickjs::Function = ctx.eval(include_str!("cookies.js"))?;
    ctx.globals().set("__metisCookies", cookies)?;
    let sockets: rquickjs::Function = ctx.eval(include_str!("sockets.js"))?;
    ctx.globals().set("__metisSockets", sockets)?;
    let platform: rquickjs::Function = ctx.eval(include_str!("platform.js"))?;
    ctx.globals().set("__metisPlatform", platform)?;
    let streams: rquickjs::Function = ctx.eval(include_str!("streams.js"))?;
    ctx.globals().set("__metisStreams", streams)?;
    // Few pages unpack anything, so this one is only compiled for those that ask for it.
    ctx.globals()
        .set("__metisCompression", include_str!("compression.js"))?;
    let fetch: rquickjs::Function = ctx.eval(include_str!("fetch.js"))?;
    ctx.globals().set("__metisFetchFactory", fetch)?;
    let animations: rquickjs::Function = ctx.eval(include_str!("animations.js"))?;
    ctx.globals().set("__metisAnimationsFactory", animations)?;
    let blob: rquickjs::Function = ctx.eval(include_str!("blob.js"))?;
    ctx.globals().set("__metisBlobFactory", blob)?;
    let style_sheet: rquickjs::Function = ctx.eval(include_str!("style_sheet.js"))?;
    ctx.globals().set("__metisStyleSheetFactory", style_sheet)?;
    let url_search_params: rquickjs::Function = ctx.eval(include_str!("url_search_params.js"))?;
    ctx.globals()
        .set("__metisURLSearchParamsFactory", url_search_params)?;
    let url: rquickjs::Function = ctx.eval(include_str!("url.js"))?;
    ctx.globals().set("__metisURLFactory", url)?;
    let xhr: rquickjs::Function = ctx.eval(include_str!("xhr.js"))?;
    ctx.globals().set("__metisXhrFactory", xhr)?;
    let range: rquickjs::Function = ctx.eval(include_str!("range.js"))?;
    ctx.globals().set("__metisRangeFactory", range)?;
    let history: rquickjs::Function = ctx.eval(include_str!("history.js"))?;
    ctx.globals().set("__metisHistoryFactory", history)?;
    let document_urls: rquickjs::Function = ctx.eval(include_str!("document_urls.js"))?;
    ctx.globals()
        .set("__metisDocumentURLsFactory", document_urls)?;
    let locations: rquickjs::Function = ctx.eval(include_str!("location.js"))?;
    ctx.globals().set("__metisLocationFactory", locations)?;
    let intl: rquickjs::Function = ctx.eval(include_str!("intl.js"))?;
    intl.call::<_, ()>((include_str!("vendor/time_zones.json"),))
        .context("Intl bootstrap failed")?;
    let crypto: rquickjs::Function = ctx.eval(include_str!("crypto.js"))?;
    let subtle: rquickjs::Function = ctx.eval(include_str!("subtle.js"))?;
    crypto
        .call::<_, ()>((random_seed()?, subtle))
        .context("Crypto bootstrap failed")?;
    Session::ensure_budget(deadline).context("Web API factory bootstrap failed")?;

    cpu_budget::arm(deadline, budget);
    let selectors: rquickjs::Function = ctx
        .eval(include_str!("selectors.js"))
        .context("Selector bootstrap failed")?;
    ctx.globals().set("__metisSelectorFactory", selectors)?;
    let events: rquickjs::Function = ctx.eval(include_str!("events.js"))?;
    ctx.globals().set("__metisEventFactory", events)?;
    let viewport_observers: rquickjs::Function = ctx.eval(include_str!("viewport_observers.js"))?;
    ctx.globals()
        .set("__metisViewportObservers", viewport_observers)?;
    let mutations: rquickjs::Function = ctx.eval(include_str!("mutations.js"))?;
    ctx.globals().set("__metisMutationFactory", mutations)?;
    let clone: rquickjs::Function = ctx.eval(include_str!("message_clone.js"))?;
    ctx.globals().set("__metisMessageCloneFactory", clone)?;
    let messaging: rquickjs::Function = ctx.eval(include_str!("messaging.js"))?;
    ctx.globals().set("__metisMessagingFactory", messaging)?;
    let traversal: rquickjs::Function = ctx.eval(include_str!("traversal.js"))?;
    ctx.globals().set("__metisTraversalFactory", traversal)?;
    let character_data: rquickjs::Function = ctx.eval(include_str!("character_data.js"))?;
    ctx.globals()
        .set("__metisCharacterDataFactory", character_data)?;
    let computed: rquickjs::Function = ctx.eval(include_str!("computed_style.js"))?;
    ctx.globals().set("__metisComputedStyleFactory", computed)?;
    let svg: rquickjs::Function = ctx.eval(include_str!("svg.js"))?;
    ctx.globals().set("__metisSVGFactory", svg)?;
    let lists: rquickjs::Function = ctx.eval(include_str!("lists.js"))?;
    ctx.globals().set("__metisListFactory", lists)?;
    let controls: rquickjs::Function = ctx.eval(include_str!("form_controls.js"))?;
    ctx.globals().set("__metisFormControlsFactory", controls)?;
    let styles: rquickjs::Function = ctx.eval(include_str!("style.js"))?;
    ctx.globals().set("__metisStyleFactory", styles)?;
    Session::ensure_budget(deadline).context("DOM factory bootstrap failed")?;

    // Compile the bridge now. Calling it will create the page's DOM, which
    // must be charged to the document along with its scripts and handlers.
    cpu_budget::arm(deadline, budget);
    let factory = ctx
        .eval(include_str!("dom.js"))
        .context("DOM bridge compilation failed")?;
    Session::ensure_budget(deadline).context("DOM bridge compilation failed")?;
    Ok(factory)
}

/// Operating-system entropy for `crypto.js`, as hexadecimal text. Uses the
/// `getrandom` system call, which the renderer's filter already permits.
fn random_seed() -> Result<String> {
    let mut seed = [0u8; 32];
    // SAFETY: the pointer and length describe a live, writable buffer.
    let read = unsafe { libc::getrandom(seed.as_mut_ptr().cast(), seed.len(), 0) };
    if read != seed.len() as isize {
        anyhow::bail!("Operating system random source unavailable");
    }
    Ok(seed.iter().map(|byte| format!("{byte:02x}")).collect())
}
