//! Compile only the browser's built-in libraries before exposing document data.
//! No page sources, attributes, URLs, or asynchronous page jobs are admitted here.
use super::{cpu_budget, fragment_parser, url_parser, Session};
use anyhow::{Context, Result};
use std::{
    cell::Cell,
    collections::BTreeMap,
    time::{Duration, Instant},
};

pub(super) fn install(
    ctx: &rquickjs::Ctx<'_>,
    deadline: &Cell<Instant>,
    budget: Duration,
) -> Result<()> {
    let parser_bootstrap = fragment_parser::install(ctx.clone());
    if parser_bootstrap.is_err() {
        ctx.catch();
    }
    Session::ensure_budget(deadline).context("HTML fragment parser bootstrap failed")?;
    parser_bootstrap.context("HTML fragment parser bootstrap failed")?;
    // The parser and factory stages contain only build-time sources.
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
    let media: rquickjs::Function = ctx.eval(include_str!("media_queries.js"))?;
    ctx.globals().set("__metisMediaFactory", media)?;
    let scheduling: rquickjs::Function = ctx.eval(include_str!("scheduling.js"))?;
    ctx.globals().set("__metisSchedulingFactory", scheduling)?;
    let fetch: rquickjs::Function = ctx.eval(include_str!("fetch.js"))?;
    ctx.globals().set("__metisFetchFactory", fetch)?;
    let url_search_params: rquickjs::Function = ctx.eval(include_str!("url_search_params.js"))?;
    ctx.globals()
        .set("__metisURLSearchParamsFactory", url_search_params)?;
    url_parser::install(ctx.clone()).context("URL parser bootstrap failed")?;
    let url: rquickjs::Function = ctx.eval(include_str!("url.js"))?;
    ctx.globals().set("__metisURLFactory", url)?;
    let xhr: rquickjs::Function = ctx.eval(include_str!("xhr.js"))?;
    ctx.globals().set("__metisXhrFactory", xhr)?;
    let range: rquickjs::Function = ctx.eval(include_str!("range.js"))?;
    ctx.globals().set("__metisRangeFactory", range)?;
    let history: rquickjs::Function = ctx.eval(include_str!("history.js"))?;
    ctx.globals().set("__metisHistoryFactory", history)?;
    let locations: rquickjs::Function = ctx.eval(include_str!("location.js"))?;
    ctx.globals().set("__metisLocationFactory", locations)?;
    let selectors: rquickjs::Function = ctx
        .eval(include_str!("selectors.js"))
        .context("Selector bootstrap failed")?;
    ctx.globals().set("__metisSelectorFactory", selectors)?;
    let events: rquickjs::Function = ctx.eval(include_str!("events.js"))?;
    ctx.globals().set("__metisEventFactory", events)?;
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
    let styles: rquickjs::Function = ctx.eval(include_str!("style.js"))?;
    ctx.globals().set("__metisStyleFactory", styles)?;
    Session::ensure_budget(deadline).context("DOM factory bootstrap failed")
}
