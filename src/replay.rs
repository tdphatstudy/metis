//! Offline render-quality tool. Only the parent opens the corpus. Parsing, layout,
//! script execution and resource discovery all run in an isolated child.
//! cargo run --example dump_dom -- page.html https://base/ cache/ out [columns] [raw|snapshot|-] [ticks] [rows]
#[path = "replay/capture.rs"]
mod capture;
#[path = "network/guard.rs"]
mod guard;
mod security;

use anyhow::{ensure, Context, Result};
use metis_engine::{
    css_import,
    engine::{self, Page},
    limits::{Limits, ResourceMode},
    protocol::{self, NavigationTiming, RenderRequest, ScriptHttpResult},
    runtime::{DocumentSources, Session},
    Viewport,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, BufReader, Read, Write},
    path::Path,
    process::Stdio,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const MODE: ResourceMode = ResourceMode::Expanded;
// Captured fixtures may also contain responses to dynamic requests, not
// just the resources of a single Render command. Keep the shared byte cap.
const MAX_CACHE_ENTRIES: usize = 512;

#[derive(Serialize, Deserialize)]
enum Operation {
    Discover,
    Imports,
    Expand,
    Static,
    /// A saved DOM after its scripts ran, shadow trees marked: a VM snapshot
    /// or `chrome.dom.html` from tools/reference.
    Snapshot,
    Run {
        ticks: u32,
        empty_ok: bool,
    },
}

#[derive(Serialize, Deserialize)]
struct Job {
    operation: Operation,
    document: RenderRequest,
}
impl Job {
    fn new(operation: Operation, url: &str) -> Self {
        Self {
            operation,
            document: RenderRequest {
                version: 1,
                html: String::new(),
                width: 100,
                rows: 24,
                javascript: false,
                resources: Default::default(),
                reader: false,
                pictures: false,
                script_sources: Default::default(),
                style_imports: Default::default(),
                base_url: url.to_owned(),
                csp: Vec::new(),
                navigation_timing: None,
                storage: Default::default(),
                limits: Limits::expanded(),
                new_layout: std::env::var("METIS_LAYOUT").is_ok_and(|v| v == "new"),
            },
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    dom: Option<String>,
    text: String,
    styles: Vec<String>,
    scripts: Vec<String>,
    requests: Vec<String>,
    diagnostics: Vec<String>,
    layout_ms: u64,
    colors: (usize, usize, usize),
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--worker") => worker(),
        Some("--capture") if args.len() == 5 => {
            capture::run(&args[2], &args[3], Path::new(&args[4]))
        }
        _ if args.len() >= 5 => replay(&args),
        _ => anyhow::bail!(
            "usage: dump_dom page.html base-url cache-dir out-prefix [columns] [raw|-] [ticks] [rows]"
        ),
    }
}

fn read_file(path: &Path, limit: usize) -> Result<Vec<u8>> {
    ensure!(
        path.symlink_metadata()?.is_file(),
        "Expected a regular corpus file"
    );
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "Corpus file exceeds byte limit");
    Ok(bytes)
}

fn load_cache(path: &Path, request: &mut RenderRequest) -> Result<()> {
    let mut remaining = request.limits.resource_bytes;
    let mut count = 0;
    for entry in fs::read_dir(path)? {
        let file = entry?.path();
        if file.extension().is_none_or(|e| e != "rc") {
            continue;
        }
        count += 1;
        ensure!(count <= MAX_CACHE_ENTRIES, "Too many cached responses");
        let bytes = read_file(&file, remaining + 32_768)?;
        let parts: Vec<_> = bytes.splitn(9, |&c| c == b'\n').collect();
        ensure!(
            parts.len() == 9 && parts[0] == b"METIS-RC1",
            "Malformed resource entry"
        );
        let key = std::str::from_utf8(parts[2])?;
        ensure!(
            key.len() <= 8192 && !key.chars().any(char::is_control),
            "Invalid resource URL"
        );
        let body = String::from_utf8_lossy(parts[8]);
        remaining = remaining
            .checked_sub(body.len())
            .context("Corpus resource budget exceeded")?;
        request.resources.insert(key.to_owned(), body.into_owned());
    }
    Ok(())
}

fn replay(args: &[String]) -> Result<()> {
    let operation = match args.get(6).map(String::as_str) {
        Some("raw") => Operation::Static,
        Some("snapshot") => Operation::Snapshot,
        _ => Operation::Run {
            ticks: args.get(7).map_or(Ok(0), |s| s.parse())?,
            empty_ok: std::env::var_os("DUMP_EMPTY_OK").is_some(),
        },
    };
    let mut job = Job::new(operation, &args[2]);
    job.document.width = args.get(5).map_or(Ok(100), |s| s.parse())?;
    job.document.rows = args.get(8).map_or(Ok(24), |s| s.parse())?;
    let bytes = read_file(Path::new(&args[1]), MODE.page_bytes_ceiling())?;
    job.document.html = String::from_utf8_lossy(&bytes).into_owned();
    load_cache(Path::new(&args[3]), &mut job.document)?;
    let report = dispatch(&job)?;
    if let Some(dom) = report.dom {
        fs::write(format!("{}.dom.html", args[4]), dom)?;
    }
    fs::write(format!("{}.txt", args[4]), &report.text)?;
    for line in report.diagnostics {
        eprintln!("{}", engine::safe_text(&line).replace('\n', " "));
    }
    let (distinct, coloured, unreadable) = report.colors;
    eprintln!(
        "layout: {} ms, {} lines",
        report.layout_ms,
        report.text.lines().count()
    );
    eprintln!(
        "colors: {distinct} distinct, {coloured} coloured runs, {unreadable} unreadable runs"
    );
    Ok(())
}

fn dispatch(job: &Job) -> Result<Report> {
    let data = protocol::encode_frame(job, protocol::request_limit(MODE))?;
    let mut child = security::sandbox()?
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Cannot start sandboxed replay worker")?;
    let result = (|| -> Result<Report> {
        child
            .stdin
            .take()
            .context("Missing worker input")?
            .write_all(&data)?;
        let stdout = child.stdout.take().context("Missing worker output")?;
        let frame = protocol::frame(&mut BufReader::new(stdout), engine::MAX_OUTPUT)?
            .context("Sandboxed replay worker closed without a result")?;
        let reply: Result<Report, String> = serde_json::from_slice(&frame)?;
        reply.map_err(|error| anyhow::anyhow!("{}", engine::safe_text(&error)))
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let report = result?;
    ensure!(status.success(), "Replay worker failed with {status}");
    Ok(report)
}

fn worker() -> Result<()> {
    security::enter(MODE.worker_memory_ceiling(), MODE)?;
    let input = protocol::frame(&mut io::stdin().lock(), protocol::request_limit(MODE))?
        .context("Missing replay request")?;
    let job: Job = serde_json::from_slice(&input)?;
    drop(input);
    let result = execute(job).map_err(|e| format!("{e:#}"));
    io::stdout().write_all(&protocol::encode_frame(&result, engine::MAX_OUTPUT)?)?;
    Ok(())
}

fn execute(job: Job) -> Result<Report> {
    let mut report = Report::default();
    let doc = job.document;
    doc.limits.validate()?;
    protocol::LocationParts::new(&doc.base_url)?;
    ensure!(
        doc.limits.mode == MODE
            && doc.html.len() <= doc.limits.page_bytes
            && doc.resources.len() <= MAX_CACHE_ENTRIES
            && doc.resource_size() <= doc.limits.resource_bytes
            && (10..=240).contains(&doc.width)
            && (1..=240).contains(&doc.rows),
        "Invalid replay input"
    );
    let page = match job.operation {
        Operation::Imports => {
            report.styles = css_import::targets(&doc.html);
            return Ok(report);
        }
        Operation::Expand => {
            doc.validate_for_mode(MODE)?;
            report.text = css_import::prepare(&doc)
                .remove(&doc.base_url)
                .context("Stylesheet expansion failed")?;
            return Ok(report);
        }
        Operation::Static | Operation::Snapshot | Operation::Discover => {
            let start = Instant::now();
            let parse = if matches!(job.operation, Operation::Snapshot) {
                engine::ParsedDocument::parse_snapshot
            } else {
                engine::ParsedDocument::parse
            };
            let mut parsed = parse(doc.html.as_bytes(), MODE)?;
            parsed.new_layout = doc.new_layout;
            let page = engine::render_parsed(
                &parsed,
                Viewport::new(doc.width, doc.rows),
                css_import::Sources {
                    raw: &doc.resources,
                    expanded: &Default::default(),
                },
                &doc.base_url,
                &[],
            )?;
            report.layout_ms = start.elapsed().as_millis() as u64;
            if matches!(job.operation, Operation::Discover) {
                for resource in page.resources {
                    if resource.script {
                        report.scripts.push(resource.target)
                    } else {
                        report.styles.push(resource.target)
                    }
                }
                return Ok(report);
            }
            page
        }
        Operation::Run { ticks, empty_ok } => run_document(&doc, ticks, empty_ok, &mut report)?,
    };
    report.colors = colour_report(&page);
    report.text = page.text();
    Ok(report)
}

/// The engine asks for absolute addresses; older captures stored a same-origin
/// request under the root-relative address the page wrote.
fn cached_response<'a>(
    resources: &'a std::collections::BTreeMap<String, String>,
    base: &str,
    target: &str,
) -> Option<&'a String> {
    resources.get(target).or_else(|| {
        let base = url::Url::parse(base).ok()?;
        let target = url::Url::parse(target).ok()?;
        (base.origin() == target.origin())
            .then(|| resources.get(&target[url::Position::BeforePath..]))
            .flatten()
    })
}

fn run_document(
    doc: &RenderRequest,
    ticks: u32,
    empty_ok: bool,
    report: &mut Report,
) -> Result<Page> {
    ensure!(ticks <= 1000, "Replay tick limit exceeded");
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
    let viewport = Viewport::new(doc.width, doc.rows);
    let mut session = Session::new_document_with_sources(
        doc.html.as_bytes(),
        DocumentSources {
            scripts: &doc.resources,
            styles: css_import::Sources {
                raw: &doc.resources,
                expanded: &Default::default(),
            },
            storage: &Default::default(),
        },
        &doc.base_url,
        &[],
        &doc.limits,
        viewport,
        Some(NavigationTiming {
            time_origin_ms: now.saturating_sub(500),
            response_start_ms: 100,
            response_end_ms: 200,
            script_start_ms: 300,
        }),
    )?;
    for step in 1..=ticks {
        session.tick(step * 100)?;
        while let Some(request) = session.take_script_http()? {
            let known = cached_response(&doc.resources, &doc.base_url, &request.target);
            if known.is_none() && request.method == "GET" && request.body.is_none() {
                report.requests.push(request.target.clone());
            }
            report.diagnostics.push(format!(
                "http {} {} -> {}",
                request.method,
                request.target,
                if known.is_some() {
                    "cached"
                } else {
                    "unavailable"
                }
            ));
            let mut result = ScriptHttpResult {
                id: request.id,
                url: request.target.clone(),
                ..Default::default()
            };
            if known.is_some() || empty_ok {
                result.status = 200;
                result.status_text = "OK".into();
                result.text = known.cloned().unwrap_or_default();
                if known.is_none() && request.target.starts_with("//") {
                    result.url = format!("https:{}", request.target);
                }
            }
            session.complete_script_http(&result)?;
        }
    }
    report.diagnostics.push(format!(
        "timers pending after run: {}",
        session.has_timers()?
    ));
    report
        .diagnostics
        .extend(session.warnings.iter().map(|w| format!("warning: {w}")));
    let dom = session.snapshot()?;
    drop(session);
    let start = Instant::now();
    let mut parsed = engine::ParsedDocument::parse_snapshot(&dom, MODE)?;
    parsed.new_layout = doc.new_layout;
    let page = engine::render_parsed(
        &parsed,
        viewport,
        css_import::Sources {
            raw: &doc.resources,
            expanded: &Default::default(),
        },
        &doc.base_url,
        &[],
    )?;
    report.layout_ms = start.elapsed().as_millis() as u64;
    report.dom = Some(String::from_utf8(dom)?);
    Ok(page)
}
/// Colour statistics for the render-quality corpus: how many distinct text colours the page
/// kept, and how many visible text runs have almost no contrast against their background.
fn colour_report(page: &Page) -> (usize, usize, usize) {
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
        }
    }
    (distinct.len(), coloured, unreadable)
}

#[cfg(test)]
mod tests {
    use super::cached_response;

    #[test]
    fn snapshot_mode_keeps_shadow_styles_inside_their_tree() {
        use super::{execute, Job, Operation};
        let text = |operation| {
            let mut job = Job::new(operation, "https://page.invalid/");
            job.document.html = concat!(
                r#"<style data-metis-scope="1">p{display:none}</style>"#,
                r#"<div><p data-metis-scope="1">Inside</p></div><p>Outside</p>"#
            )
            .into();
            execute(job).unwrap().text
        };
        let snapshot = text(Operation::Snapshot);
        assert!(
            snapshot.contains("Outside") && !snapshot.contains("Inside"),
            "{snapshot}"
        );
        // A plain document has no shadow trees, so the same rule hides both.
        assert!(!text(Operation::Static).contains("Outside"));
    }

    #[test]
    fn root_relative_captures_answer_only_same_origin_requests() {
        let resources = [("/ajax?x=1".to_string(), "body".to_string())].into();
        let base = "https://news.invalid/page";
        for target in ["/ajax?x=1", "https://news.invalid/ajax?x=1"] {
            assert!(
                cached_response(&resources, base, target).is_some(),
                "{target}"
            );
        }
        for target in [
            "https://other.invalid/ajax?x=1",
            "http://news.invalid/ajax?x=1",
            "https://news.invalid/ajax?x=2",
        ] {
            assert!(
                cached_response(&resources, base, target).is_none(),
                "{target}"
            );
        }
    }
}
