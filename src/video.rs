//! Optional FFmpeg codec worker. Only sampled RGBA frames leave its namespace.
use anyhow::{bail, Context, Result};
use metis_engine::media::Frame;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
pub const MAX_ENCODED: usize = 16 * 1024 * 1024;
pub const FPS: usize = 15;
const MAX_COLUMNS: usize = 160;
const MAX_ROWS: usize = 48;
pub const MAX_FRAMES: usize = 30 * FPS;
/// One picture. A whole clip of the largest ones takes 62 MiB.
const MAX_PIXELS: u32 = 48_000;
const MAX_SIDE: u32 = 960;
#[derive(Debug)]
pub struct Clip {
    frames: Vec<Sample>,
}
/// A decoded picture without its alpha channel, because hundreds of them are kept.
#[derive(Debug)]
struct Sample {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}
impl Sample {
    fn new(frame: &Frame) -> Self {
        let mut rgb = Vec::with_capacity(frame.rgba.len() / 4 * 3);
        for (index, pixel) in frame.rgba.as_chunks::<4>().0.iter().enumerate() {
            let index = index as u32;
            rgb.extend(crate::media_view::blend(
                *pixel,
                index % frame.width,
                index / frame.width,
            ));
        }
        Self {
            width: frame.width,
            height: frame.height,
            rgb,
        }
    }
    fn frame(&self) -> Frame {
        let mut rgba = Vec::with_capacity(self.rgb.len() / 3 * 4);
        for &[r, g, b] in self.rgb.as_chunks::<3>().0 {
            rgba.extend([r, g, b, 255]);
        }
        Frame {
            original_width: self.width,
            original_height: self.height,
            width: self.width,
            height: self.height,
            rgba,
        }
    }
}
impl Clip {
    pub fn duration(&self) -> Duration {
        Duration::from_secs_f64(self.frames.len() as f64 / FPS as f64)
    }
}
fn sealed(name: &std::ffi::CStr, data: &[u8]) -> Result<File> {
    // SAFETY: name is terminated and flags are Linux memfd flags. Ownership moves to File.
    let fd =
        unsafe { libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    // SAFETY: the successful syscall returned a new owned descriptor.
    let mut file = unsafe { File::from_raw_fd(fd) };
    file.write_all(data)?;
    file.seek(SeekFrom::Start(0))?;
    // SAFETY: fd is live, and the seal flags require no pointer arguments.
    if unsafe {
        libc::fcntl(
            fd,
            libc::F_ADD_SEALS,
            libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL,
        )
    } < 0
    {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(file)
}
fn filter() -> Result<File> {
    #[cfg(not(target_arch = "x86_64"))]
    bail!("Video sandbox currently requires x86_64");
    #[cfg(target_arch = "x86_64")]
    {
        let stmt = |code, k| libc::sock_filter {
            code,
            jt: 0,
            jf: 0,
            k,
        };
        let eq = |k, jt, jf| libc::sock_filter {
            code: (libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K) as u16,
            jt,
            jf,
            k,
        };
        let load = (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16;
        let ret = (libc::BPF_RET | libc::BPF_K) as u16;
        let deny = libc::SECCOMP_RET_ERRNO | libc::EPERM as u32;
        let mut rules = vec![
            stmt(load, 4),
            eq(0xc000003e, 1, 0),
            stmt(ret, libc::SECCOMP_RET_KILL_PROCESS),
            stmt(load, 0),
        ];
        // Dynamic loading needs read-only opens. No creation, append or write opens.
        let forbidden =
            libc::O_ACCMODE | libc::O_CREAT | libc::O_TRUNC | libc::O_APPEND | libc::O_TMPFILE;
        for (nr, offset) in [(libc::SYS_open, 24), (libc::SYS_openat, 32)] {
            rules.extend([
                eq(nr as u32, 0, 5),
                stmt(load, offset),
                stmt(
                    (libc::BPF_ALU | libc::BPF_AND | libc::BPF_K) as u16,
                    forbidden as u32,
                ),
                eq(0, 0, 1),
                stmt(ret, libc::SECCOMP_RET_ALLOW),
                stmt(ret, deny),
            ]);
        }
        // Recent FFmpeg CLIs use pipeline threads even with single-thread codecs.
        // clone3's pointed-to flags cannot be inspected by classic BPF; ENOSYS
        // makes libc use clone, whose scalar flags can be checked precisely.
        rules.extend([
            eq(libc::SYS_clone3 as u32, 0, 1),
            stmt(ret, libc::SECCOMP_RET_ERRNO | libc::ENOSYS as u32),
        ]);
        let required = (libc::CLONE_VM | libc::CLONE_SIGHAND | libc::CLONE_THREAD) as u32;
        let allowed = required
            | (libc::CLONE_FS
                | libc::CLONE_FILES
                | libc::CLONE_SYSVSEM
                | libc::CLONE_SETTLS
                | libc::CLONE_PARENT_SETTID
                | libc::CLONE_CHILD_SETTID
                | libc::CLONE_CHILD_CLEARTID) as u32;
        rules.extend([
            eq(libc::SYS_clone as u32, 0, 10),
            stmt(load, 20),
            eq(0, 0, 7),
            stmt(load, 16),
            stmt(
                (libc::BPF_ALU | libc::BPF_AND | libc::BPF_K) as u16,
                !allowed,
            ),
            eq(0, 0, 4),
            stmt(load, 16),
            stmt(
                (libc::BPF_ALU | libc::BPF_AND | libc::BPF_K) as u16,
                required,
            ),
            eq(required, 0, 1),
            stmt(ret, libc::SECCOMP_RET_ALLOW),
            stmt(ret, deny),
        ]);
        // execve starts /decoder under this filter. The namespace exposes only that
        // executable, shared libraries, /input and an isolated /dev, never host bins/home.
        // Process creation, sockets and namespace/mount operations are denied.
        let allowed = [
            libc::SYS_execve,
            libc::SYS_read,
            libc::SYS_pread64,
            libc::SYS_readv,
            libc::SYS_writev,
            libc::SYS_wait4,
            libc::SYS_waitid,
            libc::SYS_write,
            libc::SYS_close,
            libc::SYS_dup,
            libc::SYS_dup2,
            libc::SYS_dup3,
            libc::SYS_fstat,
            libc::SYS_newfstatat,
            libc::SYS_stat,
            libc::SYS_lstat,
            libc::SYS_access,
            libc::SYS_faccessat,
            libc::SYS_faccessat2,
            libc::SYS_readlink,
            libc::SYS_readlinkat,
            libc::SYS_getcwd,
            libc::SYS_getdents64,
            libc::SYS_fcntl,
            libc::SYS_lseek,
            libc::SYS_mmap,
            libc::SYS_mprotect,
            libc::SYS_munmap,
            libc::SYS_mremap,
            libc::SYS_brk,
            libc::SYS_madvise,
            libc::SYS_futex,
            libc::SYS_set_robust_list,
            libc::SYS_set_tid_address,
            libc::SYS_rseq,
            libc::SYS_arch_prctl,
            libc::SYS_getrandom,
            libc::SYS_clock_gettime,
            libc::SYS_gettimeofday,
            libc::SYS_time,
            libc::SYS_getpid,
            libc::SYS_getppid,
            libc::SYS_gettid,
            libc::SYS_getuid,
            libc::SYS_geteuid,
            libc::SYS_getgid,
            libc::SYS_getegid,
            libc::SYS_uname,
            libc::SYS_sysinfo,
            libc::SYS_sched_getaffinity,
            libc::SYS_sched_yield,
            libc::SYS_prlimit64,
            libc::SYS_getrlimit,
            libc::SYS_ioctl,
            libc::SYS_rt_sigaction,
            libc::SYS_rt_sigprocmask,
            libc::SYS_rt_sigreturn,
            libc::SYS_sigaltstack,
            libc::SYS_exit,
            libc::SYS_exit_group,
            libc::SYS_restart_syscall,
        ];
        for nr in allowed {
            rules.extend([eq(nr as u32, 0, 1), stmt(ret, libc::SECCOMP_RET_ALLOW)]);
        }
        rules.push(stmt(ret, deny));
        // SAFETY: sock_filter is a fully initialized C POD of eight bytes, with no padding.
        let data = unsafe {
            std::slice::from_raw_parts(
                rules.as_ptr().cast::<u8>(),
                rules.len() * std::mem::size_of::<libc::sock_filter>(),
            )
        };
        sealed(c"metis-video-policy", data)
    }
}
pub const MISSING: &str = "Video preview needs FFmpeg";
/// Fails with advice when previews cannot work, before a whole video is fetched for nothing.
pub fn available() -> Result<()> {
    runtime().map(drop)
}
fn runtime() -> Result<PathBuf> {
    let root = std::env::var_os("METIS_VIDEO_RUNTIME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"));
    let root = root
        .canonicalize()
        .context("Video runtime directory unavailable")?;
    if !root.join("usr/bin/ffmpeg").is_file() {
        bail!("{MISSING}: {}", crate::packages::install("ffmpeg"));
    }
    Ok(root)
}
fn command(input: &File, policy: &File, columns: usize, rows: usize) -> Result<Command> {
    let root = runtime()?;
    let (width, height) = crate::graphics::video_canvas(
        columns,
        rows,
        (MAX_COLUMNS as u32, (MAX_ROWS * 2) as u32),
        MAX_PIXELS,
    );
    let (width, height) = (width.min(MAX_SIDE), height.min(MAX_SIDE));
    let mut command = Command::new("bwrap");
    command.args([
        "--unshare-all",
        "--die-with-parent",
        "--new-session",
        "--chdir",
        "/",
        "--clearenv",
        "--dir",
        "/usr",
        "--dir",
        "/etc",
    ]);
    for name in [
        "usr/lib",
        "lib",
        "lib64",
        "usr/lib64",
        "etc/alternatives",
        "etc/ld.so.cache",
    ] {
        let source = root.join(name);
        if source.exists() {
            command.arg("--ro-bind").arg(source).arg(format!("/{name}"));
        }
    }
    command
        .arg("--ro-bind")
        .arg(root.join("usr/bin/ffmpeg"))
        .arg("/decoder")
        .args(["--dev", "/dev", "--ro-bind-data"])
        .arg(input.as_raw_fd().to_string())
        .arg("/input")
        .arg("--seccomp")
        .arg(policy.as_raw_fd().to_string())
        .args([
            "--setenv",
            "LANG",
            "C",
            "--setenv",
            "LC_ALL",
            "C",
            "--setenv",
            "OMP_NUM_THREADS",
            "1",
            "--setenv",
            "OPENBLAS_NUM_THREADS",
            "1",
            "--",
            "/decoder",
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-max_alloc",
            "16777216",
            "-filter_threads",
            "1",
            "-filter_complex_threads",
            "1",
            "-threads",
            "1",
            "-hwaccel",
            "none",
            "-max_pixels",
            "4000000",
            "-protocol_whitelist",
            "file,pipe",
            "-format_whitelist",
            "matroska,webm,mov,mp4,m4a,3gp,3g2,mj2,avi,ogg",
            "-i",
            "/input",
            "-map",
            "0:v:0",
            "-an",
            "-sn",
            "-dn",
            "-t",
            "30",
            "-frames:v",
            &MAX_FRAMES.to_string(),
            "-vf",
        ])
        .arg(format!(
            "fps={FPS},scale=w='min({},{}*dar)':h='min({},{} / dar)',setsar=1",
            width, height, height, width
        ))
        .args([
            "-threads",
            "1",
            "-pix_fmt",
            "rgba",
            "-c:v",
            "pam",
            "-f",
            "image2pipe",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let descriptors = [input.as_raw_fd(), policy.as_raw_fd()];
    // SAFETY: pre_exec uses only async-signal-safe syscalls, on inherited descriptors.
    // CLOEXEC changes affect only the forked child; no broker descriptors leak globally.
    unsafe {
        command.pre_exec(move || {
            for fd in descriptors {
                if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            for (resource, maximum) in [
                (libc::RLIMIT_AS, 1024 * 1024 * 1024),
                (libc::RLIMIT_CPU, 12),
                (libc::RLIMIT_NOFILE, 64),
            ] {
                let limit = libc::rlimit {
                    rlim_cur: maximum,
                    rlim_max: maximum,
                };
                if libc::setrlimit(resource, &limit) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    Ok(command)
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn line(reader: &mut impl BufRead, remaining: &mut usize) -> Result<String> {
    let mut bytes = Vec::new();
    reader
        .take((*remaining + 1) as u64)
        .read_until(b'\n', &mut bytes)?;
    if bytes.len() > *remaining || !bytes.ends_with(b"\n") {
        bail!("Invalid video frame header");
    }
    *remaining -= bytes.len();
    Ok(String::from_utf8(bytes)?.trim_end().into())
}
fn frame(reader: &mut impl BufRead) -> Result<Option<Frame>> {
    if reader.fill_buf()?.is_empty() {
        return Ok(None);
    }
    let mut remaining = 256;
    if line(reader, &mut remaining)? != "P7" {
        bail!("Invalid video frame format");
    }
    let mut fields = BTreeMap::new();
    loop {
        let value = line(reader, &mut remaining)?;
        if value == "ENDHDR" {
            break;
        }
        let (key, value) = value
            .split_once(' ')
            .context("Invalid video frame header")?;
        if !matches!(key, "WIDTH" | "HEIGHT" | "DEPTH" | "MAXVAL" | "TUPLTYPE")
            || fields.insert(key.to_owned(), value.to_owned()).is_some()
        {
            bail!("Invalid video frame fields");
        }
    }
    let number = |name| -> Result<u32> {
        Ok(fields
            .get(name)
            .context("Incomplete video frame")?
            .parse()?)
    };
    let width = number("WIDTH")?;
    let height = number("HEIGHT")?;
    if !(1..=MAX_SIDE).contains(&width)
        || !(1..=MAX_SIDE).contains(&height)
        || width * height > MAX_PIXELS
        || number("DEPTH")? != 4
        || number("MAXVAL")? != 255
        || fields.get("TUPLTYPE").map(String::as_str) != Some("RGB_ALPHA")
    {
        bail!("Video frame exceeds sample limits");
    }
    let mut rgba = vec![0; width as usize * height as usize * 4];
    reader.read_exact(&mut rgba)?;
    // Video frames report sample dimensions; source dimensions are not inferred from PAM.
    let frame = Frame {
        original_width: width,
        original_height: height,
        width,
        height,
        rgba,
    };
    frame.validate()?;
    Ok(Some(frame))
}
fn read_clip(reader: impl Read) -> Result<Clip> {
    let mut reader = BufReader::new(reader);
    let mut frames = Vec::new();
    while let Some(frame) = frame(&mut reader)? {
        if frames.len() >= MAX_FRAMES {
            bail!("Video frame count limit exceeded");
        }
        frames.push(Sample::new(&frame));
    }
    if frames.is_empty() {
        bail!("Video decoder returned no frames");
    }
    Ok(Clip { frames })
}
fn rss(root: u32) -> Result<usize> {
    let mut pending = vec![root];
    let mut seen = std::collections::BTreeSet::new();
    let mut total = 0;
    while let Some(pid) = pending.pop() {
        if !seen.insert(pid) {
            continue;
        }
        if seen.len() > 8 {
            bail!("Unexpected video process tree");
        }
        let path = Path::new("/proc").join(pid.to_string());
        let status = match std::fs::read_to_string(path.join("status")) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        total += status
            .lines()
            .find_map(|line| {
                line.strip_prefix("VmRSS:")?
                    .split_whitespace()
                    .next()?
                    .parse::<usize>()
                    .ok()
            })
            .unwrap_or(0);
        if status
            .lines()
            .find_map(|line| line.strip_prefix("Threads:")?.trim().parse::<usize>().ok())
            .unwrap_or(0)
            > 16
        {
            bail!("Video decoder thread limit exceeded");
        }
        match std::fs::read_to_string(path.join(format!("task/{pid}/children"))) {
            Ok(children) => pending.extend(
                children
                    .split_whitespace()
                    .filter_map(|s| s.parse::<u32>().ok()),
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(total)
}
pub fn decode(bytes: &[u8], columns: usize, rows: usize) -> Result<Arc<Clip>> {
    if bytes.len() > MAX_ENCODED {
        bail!("Video exceeds 16 MiB preview limit");
    }
    let input = sealed(c"metis-video-input", bytes)?;
    let policy = filter()?;
    let mut child = Process(
        command(&input, &policy, columns, rows)?
            .spawn()
            .context("Cannot start sandboxed video decoder")?,
    );
    let stdout = child.0.stdout.take().context("Video output unavailable")?;
    let mut stderr = child
        .0
        .stderr
        .take()
        .context("Video diagnostics unavailable")?;
    let (sender, receiver) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = sender.send(read_clip(stdout));
    });
    let (diagnostics, details) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut buffer = [0; 1024];
        let mut retained = Vec::new();
        while let Ok(n) = stderr.read(&mut buffer) {
            if n == 0 {
                break;
            }
            let count = n.min(2048usize.saturating_sub(retained.len()));
            retained.extend_from_slice(&buffer[..count]);
        }
        let _ = diagnostics.send(retained);
    });
    let started = Instant::now();
    loop {
        match receiver.recv_timeout(Duration::from_millis(10)) {
            Ok(result) => {
                let clip = match result {
                    Ok(clip) => clip,
                    Err(error) => {
                        let _ = child.0.kill();
                        let _ = child.0.wait();
                        let text = details
                            .recv_timeout(Duration::from_millis(50))
                            .unwrap_or_default();
                        let text: String = crate::clean(&String::from_utf8_lossy(&text))
                            .chars()
                            .take(300)
                            .collect();
                        return Err(error.context(text));
                    }
                };
                // EOF does not grant an unbounded wait on a compromised decoder's exit.
                while child.0.try_wait()?.is_none() {
                    if started.elapsed() > Duration::from_secs(15) {
                        bail!("Video decoder deadline exceeded");
                    }
                    if rss(child.0.id())? > 112 * 1024 {
                        bail!("Video decoder RSS limit exceeded");
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                if !child.0.wait()?.success() {
                    bail!("Video decode failed or reached sandbox limits");
                }
                return Ok(Arc::new(clip));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => bail!("Video output closed unexpectedly"),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if started.elapsed() > Duration::from_secs(15) {
            bail!("Video decoder deadline exceeded");
        }
        if rss(child.0.id())? > 112 * 1024 {
            bail!("Video decoder RSS limit exceeded");
        }
    }
}

pub struct Playback {
    pub clip: Arc<Clip>,
    position: Duration,
    started: Option<Instant>,
}
impl Playback {
    pub fn new(clip: Arc<Clip>) -> Self {
        Self {
            clip,
            position: Duration::ZERO,
            started: Some(Instant::now()),
        }
    }
    pub fn time(&self) -> Duration {
        self.position
            .saturating_add(
                self.started
                    .map(|start| start.elapsed())
                    .unwrap_or_default(),
            )
            .min(self.clip.duration())
    }
    pub fn pause(&mut self) {
        self.position = self.time();
        self.started = None;
    }
    pub fn toggle(&mut self) {
        if self.started.is_some() && self.time() < self.clip.duration() {
            self.pause();
        } else {
            if self.time() >= self.clip.duration() {
                self.position = Duration::ZERO;
            }
            self.started = Some(Instant::now());
        }
    }
    pub fn seek(&mut self, seconds: f64) {
        self.position = Duration::from_secs_f64(
            (self.time().as_secs_f64() + seconds).clamp(0., self.clip.duration().as_secs_f64()),
        );
        if self.started.is_some() {
            self.started = Some(Instant::now());
        }
    }
    pub fn playing(&self) -> bool {
        self.started.is_some() && self.time() < self.clip.duration()
    }
    pub fn index(&self) -> usize {
        let index = (self.time().as_secs_f64() * FPS as f64) as usize;
        // Every other picture is enough of a load for a remote connection.
        let index = if self.playing() && crate::player::remote() {
            index & !1
        } else {
            index
        };
        index.min(self.clip.frames.len() - 1)
    }
    pub fn frame(&self) -> Frame {
        self.clip.frames[self.index()].frame()
    }
    pub fn label(&self) -> String {
        let state = if self.time() >= self.clip.duration() {
            "Ended"
        } else if self.started.is_some() {
            "Playing"
        } else {
            "Paused"
        };
        format!("Video preview · {state} · {:.1}/{:.1}s · Frame {}/{}\nSpace play/pause · Left/Right seek 5s · Home restart · D save · First 30s, silent",self.time().as_secs_f64(),self.clip.duration().as_secs_f64(),self.index()+1,self.clip.frames.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codec_policy_denies_writes_sockets_and_process_creation() {
        if std::env::var_os("METIS_VIDEO_POLICY_CHILD").is_some() {
            let mut bytes = Vec::new();
            filter().unwrap().read_to_end(&mut bytes).unwrap();
            let mut rules: Vec<_> = bytes
                .as_chunks::<8>()
                .0
                .iter()
                .map(|chunk| libc::sock_filter {
                    code: u16::from_ne_bytes(chunk[..2].try_into().unwrap()),
                    jt: chunk[2],
                    jf: chunk[3],
                    k: u32::from_ne_bytes(chunk[4..].try_into().unwrap()),
                })
                .collect();
            let program = libc::sock_fprog {
                len: rules.len() as u16,
                filter: rules.as_mut_ptr(),
            };
            // SAFETY: the program references initialized filter instructions; subsequent
            // probes have valid scalar arguments and are expected to be denied.
            unsafe {
                assert_eq!(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0), 0);
                assert_eq!(
                    libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &program),
                    0
                );
                assert_eq!(libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0), -1);
                assert_eq!(
                    std::io::Error::last_os_error().raw_os_error(),
                    Some(libc::EPERM)
                );
                assert_eq!(
                    libc::syscall(
                        libc::SYS_clone,
                        libc::SIGCHLD,
                        0usize,
                        0usize,
                        0usize,
                        0usize
                    ),
                    -1
                );
                assert_eq!(
                    std::io::Error::last_os_error().raw_os_error(),
                    Some(libc::EPERM)
                );
            }
            assert_eq!(std::thread::spawn(|| 42).join().unwrap(), 42);
            assert_eq!(
                std::fs::write("/tmp/metis-codec-must-not-write", b"denied")
                    .unwrap_err()
                    .raw_os_error(),
                Some(libc::EPERM)
            );
            return;
        }
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "video::tests::codec_policy_denies_writes_sockets_and_process_creation",
                "--nocapture",
            ])
            .env("METIS_VIDEO_POLICY_CHILD", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    #[test]
    fn playback_pause_seek_and_restart_use_sample_timestamps() {
        let frames = (0..2 * FPS as u8)
            .map(|v| Sample {
                width: 1,
                height: 1,
                rgb: vec![v, 0, 0],
            })
            .collect();
        let mut player = Playback::new(Arc::new(Clip { frames }));
        player.pause();
        assert_eq!(player.index(), 0);
        player.seek(1.);
        assert_eq!(player.index(), FPS);
        assert!(player.label().contains("Paused"));
        player.seek(100.);
        assert!(player.label().contains("Ended"));
        player.toggle();
        assert_eq!(player.index(), 0);
        assert!(player.label().contains("Playing"));
        player.pause();
        player.seek(-100.);
        assert_eq!(player.index(), 0);
    }
    #[test]
    #[ignore = "requires an installed FFmpeg runtime and Bubblewrap"]
    fn sandbox_decodes_actual_webm_and_mp4() {
        for bytes in [
            include_bytes!("../tests/fixtures/media/fixture.webm").as_slice(),
            include_bytes!("../tests/fixtures/media/fixture.mp4").as_slice(),
        ] {
            let clip = decode(bytes, 80, 20).unwrap();
            assert!(clip.frames.len() >= 6);
            assert_ne!(clip.frames[0].rgb, clip.frames[5].rgb);
            assert_eq!(clip.duration().as_secs(), 2);
        }
        let clip = decode(include_bytes!("../tests/fixtures/media/long.webm"), 240, 80).unwrap();
        assert_eq!(clip.frames.len(), MAX_FRAMES);
        assert_eq!(clip.duration().as_secs(), 30);
        assert_eq!(
            (clip.frames[0].width, clip.frames[0].height),
            (MAX_COLUMNS as u32, (MAX_ROWS * 2) as u32)
        );
        assert!(decode(b"not a video", 80, 20).is_err());
    }
    #[test]
    fn pam_samples_are_bounded_and_complete() {
        let header = b"P7\nWIDTH 1\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n";
        let mut valid = header.to_vec();
        valid.extend([1, 2, 3, 255]);
        let clip = read_clip(&valid[..]).unwrap();
        assert_eq!(clip.frames[0].frame().rgba, [1, 2, 3, 255]);
        assert!(read_clip(header.as_slice()).is_err());
        for bad in [
            b"P7\nWIDTH 999999999\nENDHDR\n".as_slice(),
            b"P7\nWIDTH 1\nWIDTH 2\nENDHDR\n",
            b"P7\nHEADER no\nENDHDR\n",
            b"P7\nWIDTH 900\nHEIGHT 900\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
        ] {
            assert!(read_clip(bad).is_err());
        }
        assert!(read_clip(&valid.repeat(MAX_FRAMES + 1)[..]).is_err());
    }
}
