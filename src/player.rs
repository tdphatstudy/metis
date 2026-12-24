//! Hands an address to the user's own mpv. This happens only on a key press, never
//! because a page asked. mpv does its own networking and gets no cookies from Metis.
use crate::{graphics::Protocol, terminal::Depth};
use anyhow::{bail, Context, Result};
use crossterm::{
    cursor::MoveTo,
    event::{self, DisableBracketedPaste, EnableBracketedPaste},
    execute,
    style::{Print, ResetColor},
    terminal::{Clear, ClearType, EnterAlternateScreen},
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Player {
    running: Option<(Child, String)>,
    started: Option<Instant>,
    extractor: Extractor,
}

/// The address to play: the chosen target, or the page itself when a script feeds the
/// video (`blob:`) and there is nothing to open directly.
pub fn address(page: &str, base: &str, target: Option<&str>) -> Result<url::Url> {
    // Bookmarks have no document URL. Only the selected absolute web address
    // can be played, with the same validation as any other target.
    if page.is_empty() {
        let bookmark = url::Url::parse(target.context("This page has no address to play")?)?;
        crate::network::http_url(&bookmark)?;
        return Ok(bookmark);
    }
    let page = url::Url::parse(page).context("This page has no address to play")?;
    let chosen = target.and_then(|target| {
        url::Url::parse(base)
            .unwrap_or_else(|_| page.clone())
            .join(target)
            .ok()
            .filter(|url| !matches!(url.scheme(), "blob" | "data"))
    });
    let address = chosen.unwrap_or(page);
    crate::network::http_url(&address)?;
    Ok(address)
}

pub fn installed(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(name).is_file()))
}

/// Whether mpv has yt-dlp or youtube-dl to ask, looked up on a thread of its own: `PATH` may
/// name a network or Windows directory that takes seconds to answer.
#[derive(Default)]
struct Extractor(Option<std::sync::mpsc::Receiver<bool>>);

impl Extractor {
    /// Look again for every video: it may have been installed meanwhile.
    fn look_up(&mut self) {
        let (found, receiver) = std::sync::mpsc::sync_channel(1);
        let started = std::thread::Builder::new()
            .name("metis-path".into())
            .spawn(move || {
                let _ = found.send(installed("yt-dlp") || installed("youtube-dl"));
            });
        self.0 = started.is_ok().then_some(receiver);
    }
    /// The answer, if there is one yet. Never waits.
    fn found(&self) -> Option<bool> {
        self.0.as_ref()?.try_recv().ok()
    }
}

/// Where the picture goes.
#[derive(Clone, Copy)]
pub enum Place {
    Window,
    /// Drawn with characters in Metis's own terminal, for sessions without a desktop.
    Terminal {
        depth: Depth,
        ascii: bool,
    },
}
/// Whether the terminal is at the other end of an SSH connection.
pub fn remote() -> bool {
    ["SSH_CONNECTION", "SSH_TTY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
}
/// Real pixels instead of characters, when both the terminal and this mpv can do it.
fn graphics(place: Place) -> Option<(Protocol, Option<(u32, u32)>)> {
    let Place::Terminal { depth, ascii } = place else {
        return None;
    };
    let protocol = crate::graphics::protocol()?;
    if ascii || depth == Depth::Mono {
        return None;
    }
    // An mpv without this output would refuse to start.
    let outputs = Command::new("mpv")
        .arg("--vo=help")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    offered(&String::from_utf8_lossy(&outputs.stdout), protocol)
        .then(|| (protocol, crate::graphics::screen_without_pixels()))
}
fn output_name(protocol: Protocol) -> &'static str {
    match protocol {
        Protocol::Kitty => "kitty",
        Protocol::Sixel => "sixel",
    }
}
fn offered(help: &str, protocol: Protocol) -> bool {
    help.lines()
        .any(|line| line.split_whitespace().next() == Some(output_name(protocol)))
}
impl Place {
    /// A window when there is a desktop to put it on.
    pub fn choose(depth: Depth, ascii: bool) -> Self {
        let desktop = ["DISPLAY", "WAYLAND_DISPLAY"]
            .iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
        if desktop {
            Self::Window
        } else {
            Self::Terminal { depth, ascii }
        }
    }
}

fn command(
    address: &url::Url,
    place: Place,
    remote: bool,
    graphics: Option<(Protocol, Option<(u32, u32)>)>,
) -> Command {
    let mut command = Command::new("mpv");
    // Errors are reported by exit status; text would land in the middle of the screen.
    command.stderr(Stdio::null());
    match place {
        Place::Window => {
            command
                .args(["--no-terminal", "--force-window=immediate"])
                .stdin(Stdio::null())
                .stdout(Stdio::null());
            // Signals meant for Metis's terminal must not reach the player.
            std::os::unix::process::CommandExt::process_group(&mut command, 0);
        }
        Place::Terminal { depth, ascii } => {
            // mpv redraws every cell of every frame, so keep the rate low, more so over
            // SSH. A video's own title must not reach the terminal as control codes.
            let rate = match graphics {
                _ if remote => 10,
                Some((Protocol::Kitty, _)) => 24,
                _ => 15,
            };
            command.args(["--really-quiet", "--title=Metis"]);
            command.arg(format!("--vf-append=fps={rate}"));
            // The picture is small either way; ask sites for a small stream.
            let lines = if graphics.is_some() { 480 } else { 360 };
            command.arg(format!("--ytdl-raw-options-append=format-sort=res:{lines}"));
            if let Some((protocol, size)) = graphics {
                let name = output_name(protocol);
                command.arg(format!("--vo={name},tct"));
                if let Some((width, height)) = size {
                    command.arg(format!("--vo-{name}-width={width}"));
                    command.arg(format!("--vo-{name}-height={height}"));
                }
            } else if depth == Depth::Mono {
                command
                    .arg("--vo=caca")
                    .env("CACA_DRIVER", "ncurses")
                    .env("TERM", "vt100");
            } else {
                command.arg("--vo=tct");
                if depth != Depth::TrueColor {
                    command.arg("--vo-tct-256=yes");
                }
                if ascii {
                    command.arg("--vo-tct-algo=plain");
                }
            }
        }
    }
    // Everything after `--` is an address, whatever it starts with.
    command.arg("--").arg(address.as_str());
    command
}

/// Wait for the player, and take it along when Metis itself is asked to end.
fn wait(child: &mut Child) -> std::io::Result<std::process::ExitStatus> {
    let mut asked: Option<Instant> = None;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        match asked {
            None if crate::signals::received().is_some() => {
                // SAFETY: the child has not been reaped, so its process ID is still its own.
                unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGTERM) };
                asked = Some(Instant::now());
            }
            Some(at) if at.elapsed() > Duration::from_secs(1) => child.kill()?,
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// What a failed player means for the user. Quitting it (0, or 4 for Ctrl+C) is no failure.
fn explain(
    status: std::process::ExitStatus,
    elapsed: Duration,
    extractor: Option<bool>,
) -> Option<String> {
    if matches!(status.code(), Some(0 | 4)) {
        return None;
    }
    let early = elapsed < Duration::from_secs(60);
    Some(if early {
        match extractor {
            Some(false) => {
                return Some(format!(
                    "mpv could not play this address; sites like YouTube also need yt-dlp: {}",
                    crate::packages::install("yt-dlp")
                ))
            }
            Some(true) => "mpv could not play this address; an outdated yt-dlp is a common cause",
            None => {
                "mpv could not play this address; a missing or outdated yt-dlp is a common cause"
            }
        }
        .into()
    } else {
        "mpv stopped with an error".into()
    })
}

fn spawn(command: &mut Command) -> Result<Child> {
    command.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            anyhow::anyhow!(
                "mpv is not installed: {}",
                crate::packages::install("mpv yt-dlp")
            )
        } else {
            anyhow::Error::new(error).context("Cannot start mpv")
        }
    })
}

/// mpv connects on its own, so only the address it is given can be checked here.
fn allowed(address: &url::Url) -> Result<()> {
    let policy = crate::admin::policy();
    if policy.no_player {
        anyhow::bail!("The external player is turned off by administrator policy");
    }
    policy.check(address)
}

impl Player {
    /// Play an address, replacing what this session was playing.
    pub fn play(&mut self, address: &url::Url) -> Result<String> {
        allowed(address)?;
        if let Some((child, playing)) = &mut self.running {
            // Key repeat must not restart the same video.
            if playing == address.as_str() && child.try_wait()?.is_none() {
                bail!("mpv is already playing this address");
            }
        }
        self.stop()?;
        let child = spawn(&mut command(address, Place::Window, false, None))?;
        self.extractor.look_up();
        self.running = Some((child, address.to_string()));
        self.started = Some(Instant::now());
        Ok(format!(
            "Opening in mpv: {}",
            address.host_str().unwrap_or_default()
        ))
    }
    /// A message when the player has just failed. Closing it normally says nothing.
    pub fn failure(&mut self) -> Option<String> {
        let (child, _) = self.running.as_mut()?;
        let status = child.try_wait().ok()??;
        self.running = None;
        explain(
            status,
            self.started.map(|at| at.elapsed()).unwrap_or_default(),
            self.extractor.found(),
        )
    }
    /// Play in this terminal and return when the user quits. The terminal stays in raw
    /// mode: Ctrl+C then reaches mpv as a key instead of a signal that would end Metis.
    pub fn play_here(&mut self, address: &url::Url, place: Place) -> Result<Option<String>> {
        allowed(address)?;
        self.stop()?;
        let mut player = command(address, place, remote(), graphics(place));
        crate::graphics::hide();
        let mut screen = std::io::stdout();
        // mpv reads the terminal too: it must not receive this browser's mouse reports.
        let mouse = crate::terminal::mouse();
        if mouse {
            execute!(screen, crossterm::event::DisableMouseCapture)?;
        }
        execute!(
            screen,
            DisableBracketedPaste,
            ResetColor,
            Clear(ClearType::All),
            MoveTo(0, 0),
            Print("Loading video in mpv...\r\n\r\nSpace pause | Left/Right seek | 9/0 volume | q return to Metis\r\n")
        )?;
        self.extractor.look_up();
        let started = Instant::now();
        let result = spawn(&mut player).and_then(|mut child| Ok(wait(&mut child)?));
        execute!(
            screen,
            ResetColor,
            EnterAlternateScreen,
            Clear(ClearType::All),
            EnableBracketedPaste
        )?;
        if mouse {
            execute!(screen, crossterm::event::EnableMouseCapture)?;
        }
        // Keys pressed while mpv was closing are not meant for the page: `q` quits Metis.
        while event::poll(Duration::from_millis(30))? {
            event::read()?;
        }
        Ok(explain(result?, started.elapsed(), self.extractor.found()))
    }
    fn stop(&mut self) -> Result<()> {
        if let Some((mut child, _)) = self.running.take() {
            if child.try_wait()?.is_none() {
                child.kill().context("Cannot stop the previous player")?;
                child.wait()?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_search_for_the_extractor_does_not_hold_up_the_failure_message() {
        use std::os::unix::process::ExitStatusExt;
        let failed = std::process::ExitStatus::from_raw(2 << 8);
        let quick = Duration::from_secs(1);
        // The search thread has not answered.
        let (_pending, receiver) = std::sync::mpsc::sync_channel(1);
        let slow = Extractor(Some(receiver));
        let said = |found| explain(failed, quick, found).unwrap();
        assert!(said(slow.found()).contains("missing or outdated"));
        assert!(said(Some(false)).contains("also need yt-dlp"));
        assert!(said(Some(true)).contains("an outdated"));
        assert!(explain(std::process::ExitStatus::from_raw(0), quick, None).is_none());
    }

    #[test]
    fn bookmarks_need_an_explicit_absolute_web_target() {
        let url = "https://site.test/watch";
        assert_eq!(address("", "", Some(url)).unwrap().as_str(), url);
        for target in [
            None,
            Some("/watch"),
            Some("file:///tmp/movie"),
            Some("https://user:secret@site.test/"),
        ] {
            assert!(address("", "", target).is_err());
        }
    }

    #[test]
    fn only_web_addresses_reach_the_player() {
        let page = "https://site.test/watch?v=1";
        let chosen = |target| address(page, "https://cdn.test/dir/", target).map(String::from);
        assert_eq!(chosen(None).unwrap(), page);
        assert_eq!(
            chosen(Some("a.webm")).unwrap(),
            "https://cdn.test/dir/a.webm"
        );
        // Nothing to open directly: let the player work from the page.
        for target in ["blob:https://site.test/1", "data:video/mp4,x"] {
            assert_eq!(chosen(Some(target)).unwrap(), page);
        }
        assert_eq!(
            chosen(Some("--script=/tmp/x")).unwrap(),
            "https://cdn.test/dir/--script=/tmp/x"
        );
        for target in [
            "https://user:secret@site.test/",
            "file:///etc/passwd",
            "mailto:a@site.test",
        ] {
            assert!(chosen(Some(target)).is_err(), "{target}");
        }
        for page in ["", "about:blank", "file:///etc/passwd"] {
            assert!(address(page, "", None).is_err(), "{page}");
        }
    }

    #[test]
    fn the_address_is_a_single_argument_after_the_option_terminator() {
        let url = url::Url::parse("https://site.test/?a=1&b=$(id);c").unwrap();
        let terminal = |depth, ascii| Place::Terminal { depth, ascii };
        for place in [
            Place::Window,
            terminal(Depth::TrueColor, false),
            terminal(Depth::Mono, true),
        ] {
            let command = command(&url, place, false, None);
            let arguments: Vec<_> = command.get_args().collect();
            assert_eq!(
                arguments[arguments.len() - 2..],
                ["--", "https://site.test/?a=1&b=$(id);c"]
            );
        }
    }

    #[test]
    fn only_outputs_this_mpv_lists_are_used() {
        let help = "Available video outputs:\n  tct    true-color terminals\n  sixel  terminal graphics using sixels\n";
        assert!(offered(help, Protocol::Sixel));
        assert!(!offered(help, Protocol::Kitty));
        assert!(!offered("", Protocol::Sixel));
    }

    #[test]
    fn the_terminal_picture_matches_what_the_terminal_can_show() {
        let url = url::Url::parse("https://site.test/").unwrap();
        let arguments = |depth, ascii, remote| {
            command(&url, Place::Terminal { depth, ascii }, remote, None)
                .get_args()
                .map(|value| value.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let full = arguments(Depth::TrueColor, false, false);
        assert!(full.contains("--vo=tct") && !full.contains("256") && full.contains("fps=15"));
        for depth in [Depth::Ansi16, Depth::Ansi256] {
            assert!(arguments(depth, false, false).contains("--vo-tct-256=yes"));
        }
        assert!(arguments(Depth::Ansi16, true, true).contains("--vo-tct-algo=plain"));
        assert!(arguments(Depth::TrueColor, false, true).contains("fps=10"));
        assert!(arguments(Depth::Mono, false, false).contains("--vo=caca"));
        let pixels = |protocol, size, remote| {
            let place = Place::Terminal {
                depth: Depth::Ansi256,
                ascii: false,
            };
            command(&url, place, remote, Some((protocol, size)))
                .get_args()
                .map(|value| value.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let sixel = pixels(Protocol::Sixel, Some((1100, 600)), false);
        assert!(sixel.contains("--vo=sixel,tct --vo-sixel-width=1100 --vo-sixel-height=600"));
        let kitty = pixels(Protocol::Kitty, None, false);
        assert!(kitty.contains("--vo=kitty,tct") && kitty.contains("fps=24"));
        assert!(!kitty.contains("-width"));
        assert!(pixels(Protocol::Kitty, None, true).contains("fps=10"));
    }
}
