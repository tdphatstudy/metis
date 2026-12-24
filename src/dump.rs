//! `metis --dump URL`: the same broker, sandbox and layout as the browser, printed once.
//! Nothing is kept: cookies and caches go to a directory that is removed afterwards.
use crate::{limits::ResourceMode, network};
use anyhow::{bail, Context, Result};
use std::{io::Write, os::unix::fs::DirBuilderExt, path::PathBuf};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn run(address: &str, width: usize, mode: Option<ResourceMode>) -> Result<()> {
    let url = crate::normalize_address(address)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("metis-dump-{}-{stamp}", std::process::id()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .context("Cannot create a temporary directory")?;
    let scratch = Scratch(dir);
    let limits = crate::limits::Limits::for_mode(mode.unwrap_or_default());
    let mut broker = network::Broker::new(&scratch.0, limits)?;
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
