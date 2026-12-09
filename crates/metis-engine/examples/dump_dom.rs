//! Debug aid: run a saved page through the engine and write the DOM that
//! scripts produced, plus the rendered text.
//!
//! `cargo run --example dump_dom -- page.html https://base/ resource-cache-dir out-prefix [columns] [raw]`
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
        for _ in 0..7 {
            let Some(at) = rest.iter().position(|b| *b == b'\n') else {
                break;
            };
            lines.push(String::from_utf8_lossy(&rest[..at]).into_owned());
            rest = &rest[at + 1..];
        }
        if lines.len() == 7 && lines[0] == "METIS-RC1" {
            resources.insert(lines[2].clone(), String::from_utf8_lossy(rest).into_owned());
        }
    }
    if args.get(6).is_some_and(|a| a == "raw") {
        // The input is already a DOM snapshot: only lay it out.
        let page =
            metis_engine::engine::render_with_policy(&html, columns, &resources, &args[2], &[])?;
        std::fs::write(format!("{}.txt", args[4]), page.text())?;
        println!("{} resources, {} lines", resources.len(), page.lines.len());
        return Ok(());
    }
    let session = metis_engine::runtime::Session::new_policy_with_width(
        &html,
        &resources,
        &args[2],
        &[],
        &Default::default(),
        columns,
    )?;
    for warning in &session.warnings {
        eprintln!("warning: {warning}");
    }
    let dom = session.snapshot()?;
    std::fs::write(format!("{}.dom.html", args[4]), &dom)?;
    let page = metis_engine::engine::render_with_policy(&dom, columns, &resources, &args[2], &[])?;
    std::fs::write(format!("{}.txt", args[4]), page.text())?;
    println!("{} resources, {} lines", resources.len(), page.lines.len());
    Ok(())
}
