use metis_engine::{csp, engine, limits, protocol, runtime};
mod blocklist;
mod browser;
mod chrome;
mod config;
mod cookies;
mod downloads;
mod forms;
mod input;
mod media_view;
mod network;
mod page_background;
mod player;
mod profiles;
mod resource_cache;
mod security;
mod suggestions;
mod terminal;
mod video;
mod worker;
use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use crossterm::{
    event::{DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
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
    /// Capacity preset for this session: standard or expanded
    #[arg(long, value_name = "MODE")]
    resource_mode: Option<limits::ResourceMode>,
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
fn sandbox() -> Result<Command> {
    let exe = std::env::current_exe()?;
    let mut c = Command::new("bwrap");
    c.args([
        "--unshare-all",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
        "--ro-bind",
        "/usr",
        "/usr",
    ]);
    for p in ["/lib", "/lib64"] {
        if std::path::Path::new(p).exists() {
            c.args(["--ro-bind", p, p]);
        }
    }
    c.args([
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--tmpfs",
        "/tmp",
        "--ro-bind",
    ])
    .arg(exe)
    .args(["/metis", "--", "/metis", "--worker"]);
    Ok(c)
}
fn render(html: Vec<u8>, width: usize) -> Result<engine::Page> {
    render_request(&protocol::RenderRequest {
        version: 1,
        html: String::from_utf8_lossy(&html).into_owned(),
        width,
        javascript: false,
        style_imports: Default::default(),
        resources: Default::default(),
        limits: Default::default(),
        base_url: "https://metis.invalid/".into(),
        csp: Vec::new(),
        navigation_timing: None,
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
struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            DisableMouseCapture,
            DisableBracketedPaste,
            LeaveAlternateScreen
        );
        terminal::pop_title();
    }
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
        return Ok(());
    }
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
    enable_raw_mode()?;
    let _screen = Screen;
    terminal::push_title();
    execute!(io::stdout(), EnterAlternateScreen, EnableBracketedPaste)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let (profile, _lock) = if let Some(name) = args.profile {
        if !valid_name(&name) {
            bail!("Invalid profile name");
        }
        if !base.join(&name).exists() {
            profiles::create(&base, &name)?;
        }
        let lock = profiles::open(&base, &name)?;
        (name, lock)
    } else {
        match profiles::choose(&mut terminal, &base)? {
            Some(chosen) => chosen,
            None => return Ok(()),
        }
    };
    let dir = base.join(&profile);
    let db = Connection::open(dir.join("browser.sqlite"))?;
    db.busy_timeout(std::time::Duration::from_secs(2))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS history(url TEXT NOT NULL, visited INTEGER NOT NULL); CREATE TABLE IF NOT EXISTS bookmarks(url TEXT PRIMARY KEY);")?;
    match browser::run(&mut terminal, &db, &profile, args.url, args.resource_mode)? {
        browser::Exit::Quit => Ok(()),
        browser::Exit::Expanded(url) => {
            // Give the terminal and the profile back, then become a new Metis in Expanded mode.
            drop(terminal);
            drop(db);
            drop(_lock);
            drop(_screen);
            use std::os::unix::process::CommandExt;
            let error = Command::new(std::env::current_exe()?)
                .args(["--profile", &profile, "--resource-mode", "expanded", &url])
                .exec();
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
