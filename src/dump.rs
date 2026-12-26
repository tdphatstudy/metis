//! `metis --dump URL`: the same broker, sandbox and layout as the browser, printed once.
//! Nothing is kept: cookies and caches go to a directory that is removed afterwards.
use crate::{limits::ResourceMode, network};
use anyhow::{bail, Result};
use std::{
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

/// How long a page with timers or pending requests gets to show its content.
const SETTLE: Duration = Duration::from_secs(5);
/// The same for a page that has shown nothing yet, as applications that load themselves do.
const SETTLE_BLANK: Duration = Duration::from_secs(15);

/// Run the page's background work as the browser would, until it is quiet.
fn settle(
    broker: &mut network::Broker,
    mut page: Box<crate::engine::Page>,
    width: usize,
) -> Box<crate::engine::Page> {
    let start = Instant::now();
    let mut ticks = 0;
    while page.has_timers
        && (start.elapsed() < SETTLE
            || start.elapsed() < SETTLE_BLANK && network::diagnose::blank(&page))
    {
        std::thread::sleep(Duration::from_millis(100));
        match broker.command(crate::protocol::Command::Tick { width, row: None }) {
            Ok(reply) => {
                ticks += 1;
                if let Some(next) = reply.page {
                    page = Box::new(next);
                }
            }
            Err(error) => {
                crate::trace::line(|| format!("tick failed: {error:#}"));
                break;
            }
        }
    }
    crate::trace::line(|| {
        let state = if page.has_timers {
            "work still pending"
        } else {
            "quiet"
        };
        format!("{ticks} background ticks; {state}")
    });
    page
}

/// One load of the address, run until it is quiet.
fn load(broker: &mut network::Broker, url: &str, width: usize) -> Result<Box<crate::engine::Page>> {
    let outcome = match broker.begin_load(url, width, 24, None, None, None)? {
        network::Load::Fetch(transfer) => {
            let answer = transfer.run(None).map_err(|error| {
                match network::diagnose::explain(&format!("{error:#}")) {
                    Some(plain) => error.context(plain),
                    None => error,
                }
            });
            broker.finish_load(answer, width, 24, true)?
        }
        network::Load::Fragment(page) => network::Outcome::Page(page),
    };
    let network::Outcome::Page(page) = outcome else {
        bail!("Only documents can be dumped");
    };
    Ok(settle(broker, page, width))
}

/// What the page reported about itself, for `--trace`.
fn report(page: &crate::engine::Page) {
    if let Some((script, layout)) = page.timing {
        crate::trace::line(|| {
            format!("last pass: scripts started in {script} ms, layout {layout} ms")
        });
    }
    for warning in &page.warnings {
        crate::trace::line(|| format!("warning: {warning}"));
    }
    for line in &page.console {
        crate::trace::line(|| format!("console {line}"));
    }
}

/// A signal does not unwind, so it has to take the directory along itself.
fn end_on_signal(dir: PathBuf) -> Result<()> {
    crate::signals::install()?;
    std::thread::spawn(move || loop {
        if let Some(signal) = crate::signals::received() {
            let _ = std::fs::remove_dir_all(&dir);
            std::process::exit(128 + signal);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    });
    Ok(())
}

pub fn run(address: &str, width: usize, mode: Option<ResourceMode>) -> Result<()> {
    let url = crate::normalize_address(address)?;
    let scratch = crate::scratch::Scratch::new("dump")?;
    end_on_signal(scratch.path().to_owned())?;
    let limits = crate::limits::Limits::for_mode(mode.unwrap_or_default());
    let mut broker = network::Broker::new(scratch.path(), limits)?;
    broker.select((1, 1));
    // As in the browser, unless the budget was chosen: a page that does not fit the Standard
    // one is opened once more with the larger.
    crate::admin::set_auto_expand(mode.is_none());
    let mut page = load(&mut broker, &url, width)?;
    if network::diagnose::blank(&page) && broker.raise_outgrown(Some(&page)) {
        crate::trace::line(|| "over the budget; loading once more in Expanded mode".to_owned());
        page = load(&mut broker, &url, width)?;
    }
    if crate::trace::enabled() {
        report(&page);
    }
    if network::diagnose::blank(&page) {
        match network::diagnose::reason(&page) {
            Some(why) => bail!("The page has no readable content: {why}"),
            None => bail!(
                "The page has no readable content; it may need web features Metis does not run"
            ),
        }
    }
    let base = if page.base_url.is_empty() {
        &page.url
    } else {
        &page.base_url
    };
    let base = url::Url::parse(base).ok();
    // A closed pipe (`| head`) ends the output; it is not a failure.
    let mut out = std::io::stdout().lock();
    let written = (|| -> std::io::Result<()> {
        writeln!(out, "{}", crate::clean(&page.text()))?;
        if !page.links.is_empty() {
            writeln!(out)?;
        }
        for (index, link) in page.links.iter().enumerate() {
            if let (None, Some(Ok(target))) =
                (link.form, base.as_ref().map(|b| b.join(&link.target)))
            {
                writeln!(out, "[{}] {target}", index + 1)?;
            }
        }
        Ok(())
    })();
    match written {
        Err(error) if error.kind() != std::io::ErrorKind::BrokenPipe => Err(error.into()),
        _ => Ok(()),
    }
}
