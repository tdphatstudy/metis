use metis_engine::{csp, engine, limits, protocol, runtime};
mod admin;
mod browser;
mod chrome;
mod config;
mod cookies;
mod downloads;
mod dump;
mod forms;
mod graphics;
mod i18n;
mod input;
mod media_view;
mod network;
mod packages;
mod page_background;
mod player;
mod profiles;
mod resource_cache;
mod scratch;
mod security;
mod signals;
mod suggestions;
mod terminal;
mod trace;
mod video;
mod worker;
use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use metis_engine::blocklist;
use ratatui::{backend::CrosstermBackend, Terminal};
use rusqlite::Connection;
use std::{io, path::PathBuf, process::Command};
#[derive(Parser)]
#[command(
    version,
    about = "Terminal browser with an interactive profile picker",
    long_about = "Launch Metis without arguments to choose or create a profile, then browse using the TUI address bar. A URL and --profile are optional shortcuts."
)]
struct Args {
    /// Optional starting URL; otherwise enter an address inside the TUI
    url: Option<String>,
    /// Skip the profile picker and open this profile
    #[arg(long)]
    profile: Option<String>,
    /// Browse with a throwaway profile: no history, cookies or cache are kept
    #[arg(long, conflicts_with_all = ["profile", "dump"])]
    private: bool,
    /// Capacity preset for this session: standard or expanded
    #[arg(long, value_name = "MODE")]
    resource_mode: Option<limits::ResourceMode>,
    /// Keep inline images off for this browser session
    #[arg(long)]
    no_images: bool,
    /// Reduce background traffic in this browser session
    #[arg(long)]
    data_saver: bool,
    /// Print the page at URL as text with its link list, then exit; uses a throwaway profile
    #[arg(long, requires = "url", conflicts_with = "profile")]
    dump: bool,
    /// With --dump, report timings, downloads and console output on standard error
    #[arg(long, requires = "dump")]
    trace: bool,
    /// Line width for --dump
    #[arg(long, default_value_t = 80, requires = "dump", value_parser = clap::value_parser!(u16).range(20..=240))]
    width: u16,
    #[arg(long, hide = true, default_value = "standard")]
    worker_resource_mode: limits::ResourceMode,
    #[arg(long, hide = true)]
    worker: bool,
    #[arg(long, hide = true, default_value_t = 192)]
    worker_memory_mb: usize,
    #[command(subcommand)]
    command: Option<Action>,
}
#[derive(Subcommand)]
enum Action {
    Doctor,
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },
}
#[derive(Subcommand)]
enum ProfileAction {
    List,
    Create { name: String },
}
fn root() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("XDG_DATA_HOME") {
        return Ok(PathBuf::from(p).join("metis"));
    }
    Ok(
        PathBuf::from(std::env::var_os("HOME").context("HOME unavailable")?)
            .join(".local/share/metis"),
    )
}
use profiles::valid_name;
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect()
}
fn render(html: Vec<u8>, width: usize) -> Result<engine::Page> {
    render_request(&protocol::RenderRequest {
        version: 1,
        html: String::from_utf8_lossy(&html).into_owned(),
        width,
        rows: 24,
        javascript: false,
        reader: false,
        pictures: false,
        script_sources: Default::default(),
        style_imports: Default::default(),
        resources: Default::default(),
        limits: Default::default(),
        base_url: "https://metis.invalid/".into(),
        csp: Vec::new(),
        navigation_timing: None,
        storage: Default::default(),
        new_layout: false,
    })
}
fn render_request(request: &protocol::RenderRequest) -> Result<engine::Page> {
    worker::Worker::spawn(&request.limits)?.render(request)
}
fn normalize_address(value: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty() {
        bail!("Enter a website address.");
    }
    let candidate = if value.contains("://") {
        value.to_owned()
    } else {
        format!("https://{value}")
    };
    let url = url::Url::parse(&candidate)?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        bail!("Enter an HTTP or HTTPS website address.");
    }
    Ok(url.into())
}
/// What a session holds on to until it ends.
enum Kept {
    Lock(#[allow(dead_code)] profiles::ProfileLock),
    Scratch(#[allow(dead_code)] scratch::Scratch),
}
struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        terminal::restore();
    }
}
/// Give the terminal back and report the signal to the caller. Nothing else is dropped: after a
/// hangup the terminal is gone, and code that reports a failed write to it would panic.
fn end(signal: i32) -> ! {
    terminal::restore();
    std::process::exit(128 + signal)
}
fn main() -> Result<()> {
    let args = Args::parse();
    if args.worker {
        return worker::run(args.worker_memory_mb, args.worker_resource_mode);
    }
    if matches!(args.command, Some(Action::Doctor)) {
        println!(
            "bubblewrap: {}",
            Command::new("bwrap").arg("--version").output().is_ok()
        );
        let probe = render(b"<p>probe</p>".to_vec(), 80).context("Sandbox probe failed")?;
        if probe.text().trim() != "probe" {
            bail!("Sandbox probe returned incorrect content");
        }
        println!("sandbox probe: true");
        // Optional, so their absence is no failure.
        let mut missing = Vec::new();
        for (tool, found) in [
            ("mpv", player::installed("mpv")),
            ("yt-dlp", player::installed("yt-dlp")),
            ("ffmpeg", video::available().is_ok()),
        ] {
            println!("{tool} (optional, for videos): {found}");
            if !found {
                missing.push(tool);
            }
        }
        if !missing.is_empty() {
            println!("to play videos: {}", packages::install(&missing.join(" ")));
        }
        return Ok(());
    }
    admin::load()?;
    let base = root()?;
    if let Some(Action::Profile { action }) = args.command {
        match action {
            ProfileAction::List => {
                for name in profiles::list(&base)? {
                    println!("{name}");
                }
            }
            ProfileAction::Create { name } => {
                if !valid_name(&name) {
                    bail!("Invalid profile name");
                }
                profiles::create(&base, &name)?;
            }
        }
        return Ok(());
    }
    if args.dump {
        let address = args.url.as_deref().unwrap_or_default();
        if args.trace {
            trace::enable();
        }
        return dump::run(address, args.width.into(), args.resource_mode);
    }
    signals::install()?;
    terminal::install_panic_hook();
    let _screen = Screen;
    terminal::enter()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let choice = if args.private {
        profiles::Choice::Private
    } else if let Some(name) = args.profile {
        if !valid_name(&name) {
            bail!("Invalid profile name");
        }
        if !base.join(&name).exists() {
            profiles::create(&base, &name)?;
        }
        let lock = profiles::open(&base, &name)?;
        profiles::Choice::Profile(name, lock)
    } else {
        profiles::choose(&mut terminal, &base)?
    };
    // `kept` is the profile's lock or the private session's directory.
    let (place, kept) = match choice {
        profiles::Choice::Profile(name, lock) => {
            (profiles::Place::profile(&base, &name)?, Kept::Lock(lock))
        }
        profiles::Choice::Private => {
            let scratch = scratch::Scratch::new("private")?;
            (
                profiles::Place::private(&base, &scratch),
                Kept::Scratch(scratch),
            )
        }
        profiles::Choice::Quit => match signals::received() {
            Some(signal) => end(signal),
            None => return Ok(()),
        },
    };
    let db = Connection::open(place.data.join("browser.sqlite"))?;
    db.busy_timeout(std::time::Duration::from_secs(2))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS history(url TEXT NOT NULL, visited INTEGER NOT NULL); CREATE TABLE IF NOT EXISTS bookmarks(url TEXT PRIMARY KEY);")?;
    let options = browser::Options {
        resource_mode: args.resource_mode,
        no_images: args.no_images,
        data_saver: args.data_saver,
    };
    match browser::run(&mut terminal, &db, &place, args.url, options)? {
        browser::Exit::Quit => Ok(()),
        browser::Exit::Signal(signal) => {
            drop(db);
            drop(kept);
            end(signal)
        }
        browser::Exit::Expanded(url) => {
            // Give the terminal and the profile back, then become a new Metis in Expanded mode.
            drop(terminal);
            drop(db);
            let private = matches!(kept, Kept::Scratch(_));
            drop(kept);
            drop(_screen);
            use std::os::unix::process::CommandExt;
            let mut again = Command::new(std::env::current_exe()?);
            if private {
                again.arg("--private");
            } else {
                again.args(["--profile", &place.name]);
            }
            if args.no_images {
                again.arg("--no-images");
            }
            if args.data_saver {
                again.arg("--data-saver");
            }
            let error = again.args(["--resource-mode", "expanded", &url]).exec();
            bail!("Cannot restart in Expanded mode: {error}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resource_capacity_is_optional_and_worker_capacity_is_separate() {
        let args = Args::try_parse_from(["metis"]).unwrap();
        assert!(args.resource_mode.is_none());
        assert_eq!(args.worker_resource_mode, limits::ResourceMode::Standard);
        let args = Args::try_parse_from(["metis", "--resource-mode", "expanded"]).unwrap();
        assert_eq!(args.resource_mode, Some(limits::ResourceMode::Expanded));
        assert!(!args.worker);
        assert_eq!(args.worker_resource_mode, limits::ResourceMode::Standard);
        assert!(Args::try_parse_from(["metis", "--resource-mode", "unlimited"]).is_err());
    }
    #[test]
    fn profile_names_cannot_escape_directory() {
        for s in ["", "..", "../x", "a/b", "a\\b"] {
            assert!(!valid_name(s));
        }
        assert!(valid_name("work-1"));
    }
    #[test]
    fn address_bar_accepts_domains_and_explicit_urls() {
        assert_eq!(
            normalize_address(" github.com ").unwrap(),
            "https://github.com/"
        );
        assert_eq!(
            normalize_address("http://localhost:8080/path").unwrap(),
            "http://localhost:8080/path"
        );
        assert!(normalize_address("file:///etc/passwd").is_err());
        assert!(normalize_address("").is_err());
    }
    #[test]
    fn profile_lifecycle_keeps_data_and_locks_separate() {
        let base = std::env::temp_dir().join(format!("metis-profiles-test-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        assert!(profiles::list(&base).unwrap().is_empty());
        profiles::create(&base, "work").unwrap();
        profiles::create(&base, "personal").unwrap();
        assert!(profiles::create(&base, "work").is_err());
        assert!(profiles::create(&base, "../escape").is_err());
        assert_eq!(profiles::list(&base).unwrap(), vec!["personal", "work"]);
        let first = profiles::open(&base, "work").unwrap();
        assert!(profiles::open(&base, "work").is_err());
        let other = profiles::open(&base, "personal").unwrap();
        drop(first);
        assert!(profiles::open(&base, "work").is_ok());
        drop(other);
        std::fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn strips_terminal_controls() {
        assert_eq!(clean("a\u{1b}]52;secret\u{7}\nb"), "a]52;secret\nb");
    }
}
