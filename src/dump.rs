//! `metis --dump URL`: the same broker, sandbox and layout as the browser, printed once.
//! Nothing is kept: cookies and caches go to a directory that is removed afterwards.
use crate::{limits::ResourceMode, network};
use anyhow::{bail, Result};
use std::{io::Write, path::PathBuf};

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
    let outcome = match broker.begin_load(&url, width, 24, None, None, None)? {
        network::Load::Fetch(transfer) => {
            broker.finish_load(transfer.run(None), width, 24, true)?
        }
        network::Load::Fragment(page) => network::Outcome::Page(page),
    };
    let network::Outcome::Page(page) = outcome else {
        bail!("Only documents can be dumped");
    };
    if page.lines.iter().all(|line| line.trim().is_empty()) {
        bail!("The page has no readable content; it may need web features Metis does not run");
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
