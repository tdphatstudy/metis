//! Debug aid: run a saved page through the engine and write the DOM that
//! scripts produced, plus the rendered text.
//!
//! `cargo run --example dump_dom -- page.html https://base/ resource-cache-dir out-prefix [columns] [raw|-] [ticks]`
//! Resources are read from Metis resource-cache entries (`*.rc`) in the
//! directory, so a page browsed once can be replayed offline.
use std::collections::BTreeMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 {
        return Err("usage: dump_dom page.html base-url cache-dir out-prefix [columns]".into());
    }
    let html = std::fs::read(&args[1])?;
    let columns = args.get(5).map_or(Ok(100), |c| c.parse())?;
    let mut resources = BTreeMap::new();
    for entry in std::fs::read_dir(&args[3])? {
        let path = entry?.path();
        if path.extension().is_none_or(|e| e != "rc") {
            continue;
        }
        let bytes = std::fs::read(&path)?;
        let mut rest = &bytes[..];
        let mut lines = Vec::new();
        for _ in 0..8 {
            let Some(at) = rest.iter().position(|b| *b == b'\n') else {
                break;
            };
            lines.push(String::from_utf8_lossy(&rest[..at]).into_owned());
            rest = &rest[at + 1..];
        }
        if lines.len() == 8 && lines[0] == "METIS-RC1" {
            resources.insert(lines[2].clone(), String::from_utf8_lossy(rest).into_owned());
        }
    }
    if args.get(6).is_some_and(|a| a == "raw") {
        // The input is already a DOM snapshot. Use the static fallback.
        let started = std::time::Instant::now();
        let page =
            metis_engine::engine::render_with_policy(&html, columns, &resources, &args[2], &[])?;
        eprintln!(
            "layout: {} ms, {} lines",
            started.elapsed().as_millis(),
            page.lines.len()
        );
        std::fs::write(format!("{}.txt", args[4]), page.text())?;
        colour_report(&page);
        println!("{} resources, {} lines", resources.len(), page.lines.len());
        return Ok(());
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis() as u64;
    let mut session = metis_engine::runtime::Session::new_document(
        &html,
        &resources,
        &args[2],
        &[],
        &metis_engine::limits::Limits::expanded(),
        columns,
        Some(metis_engine::protocol::NavigationTiming {
            time_origin_ms: now.saturating_sub(500),
            response_start_ms: 100,
            response_end_ms: 200,
            script_start_ms: 300,
        }),
    )?;
    for warning in &session.warnings {
        eprintln!("warning: {warning}");
    }
    // Let timers run, and answer script network requests as a failed fetch
    // (or from the resource directory) while logging what the page asked for.
    for step in 1..=args.get(7).map_or(0, |n| n.parse().unwrap_or(0u32)) {
        // The worker passes the time since the document started.
        let started = std::time::Instant::now();
        session.tick(step * 100)?;
        if std::env::var_os("DUMP_TIMES").is_some() && started.elapsed().as_millis() > 150 {
            eprintln!("tick {step}: {} ms", started.elapsed().as_millis());
        }
        while let Some(request) = session.take_script_http()? {
            let known = resources.get(&request.target);
            if std::env::var_os("DUMP_BODIES").is_some() {
                eprintln!("headers {:?} cors {}", request.headers, request.allow_cors);
                if let Some(body) = &request.body {
                    eprintln!("body {body}");
                }
            }
            eprintln!(
                "http {} {} -> {}",
                request.method,
                request.target,
                if known.is_some() {
                    "cached"
                } else {
                    "unavailable"
                }
            );
            let mut result = metis_engine::protocol::ScriptHttpResult {
                id: request.id,
                url: request.target.clone(),
                ..Default::default()
            };
            if let Some(text) = known {
                result.status = 200;
                result.status_text = "OK".into();
                result.text = text.clone();
            } else if std::env::var_os("DUMP_EMPTY_OK").is_some() {
                // Answer unknown requests with an empty success to see whether
                // the page was only waiting on a reply.
                result.status = 200;
                result.status_text = "OK".into();
                result.url = if request.target.starts_with("//") {
                    format!("https:{}", request.target)
                } else {
                    request.target.clone()
                };
            }
            session.complete_script_http(&result)?;
        }
    }
    eprintln!("timers pending after run: {}", session.has_timers()?);
    for warning in &session.warnings {
        eprintln!("late warning: {warning}");
    }
    let snap_started = std::time::Instant::now();
    let dom = session.snapshot()?;
    eprintln!(
        "snapshot: {} ms, {} bytes",
        snap_started.elapsed().as_millis(),
        dom.len()
    );
    let layout_started = std::time::Instant::now();
    let parsed = metis_engine::engine::ParsedDocument::parse_snapshot(
        &dom,
        metis_engine::limits::ResourceMode::Expanded,
    )?;
    let page = metis_engine::engine::render_parsed(
        &parsed,
        columns,
        metis_engine::css_import::Sources {
            raw: &resources,
            expanded: &Default::default(),
        },
        &args[2],
        &[],
    )?;
    eprintln!(
        "layout: {} ms, {} lines",
        layout_started.elapsed().as_millis(),
        page.lines.len()
    );
    std::fs::write(format!("{}.dom.html", args[4]), &dom)?;
    std::fs::write(format!("{}.txt", args[4]), page.text())?;
    colour_report(&page);
    println!(
        "{} resources, {} lines, dock {:?}",
        resources.len(),
        page.lines.len(),
        page.dock
    );
    Ok(())
}

/// Colour statistics for the render-quality corpus: how many distinct text colours the page
/// kept, and how many visible text runs have almost no contrast against their background.
fn colour_report(page: &metis_engine::engine::Page) {
    let canvas = page
        .canvas
        .background
        .as_deref()
        .and_then(metis_engine::colors::rgb)
        .unwrap_or((255, 255, 255));
    let mut distinct = std::collections::HashSet::new();
    let (mut coloured, mut unreadable) = (0, 0);
    for run in &page.runs {
        let Some(line) = page.lines.get(run.line) else {
            continue;
        };
        let visible = line
            .chars()
            .skip(run.start)
            .take(run.end.saturating_sub(run.start));
        if visible.filter(|c| !c.is_whitespace()).count() == 0 {
            continue;
        }
        let Some(fg) = run
            .style
            .color
            .as_deref()
            .and_then(metis_engine::colors::rgb)
        else {
            continue;
        };
        coloured += 1;
        distinct.insert(fg);
        let bg = run
            .style
            .background
            .as_deref()
            .and_then(metis_engine::colors::rgb)
            .unwrap_or(canvas);
        if metis_engine::colors::contrast(fg, bg) < 1.5 {
            unreadable += 1;
            if std::env::var_os("METIS_COLOR_DEBUG").is_some() {
                let text: String = line
                    .chars()
                    .skip(run.start)
                    .take(run.end - run.start)
                    .collect();
                eprintln!(
                    "unreadable: fg={:?} bg={:?} text={:?}",
                    run.style.color,
                    run.style.background,
                    text.trim()
                );
            }
        }
    }
    eprintln!(
        "colors: {} distinct, {coloured} coloured runs, {unreadable} unreadable runs",
        distinct.len()
    );
}
