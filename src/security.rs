//! Renderer syscall policy. Installed after startup, before any untrusted parsing.
use anyhow::{bail, Result};
use std::{io, process::Command};

pub fn sandbox() -> Result<Command> {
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

pub fn enter(memory_mb: usize, mode: metis_engine::limits::ResourceMode) -> Result<()> {
    if !(64..=mode.worker_memory_ceiling()).contains(&memory_mb) {
        bail!("Invalid worker memory limit");
    }
    for (resource, limit) in [
        (libc::RLIMIT_AS, memory_mb as u64 * 1024 * 1024),
        (
            libc::RLIMIT_CPU,
            if mode == metis_engine::limits::ResourceMode::Expanded {
                600
            } else {
                60
            },
        ),
    ] {
        let bound = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        // SAFETY: resource constants and pointer to initialized rlimit are valid.
        if unsafe { libc::setrlimit(resource, &bound) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
    }
    restrict_worker()
}

fn restrict_worker() -> Result<()> {
    #[cfg(not(target_arch = "x86_64"))]
    bail!("Renderer syscall sandbox currently requires x86_64");
    #[cfg(target_arch = "x86_64")]
    {
        fn stmt(code: u16, k: u32) -> libc::sock_filter {
            libc::sock_filter {
                code,
                jt: 0,
                jf: 0,
                k,
            }
        }
        fn jump(k: u32, jt: u8, jf: u8) -> libc::sock_filter {
            libc::sock_filter {
                code: (libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K) as u16,
                jt,
                jf,
                k,
            }
        }
        let load = (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16;
        let ret = (libc::BPF_RET | libc::BPF_K) as u16;
        let mut filter = vec![
            stmt(load, 4),
            jump(0xc000003e, 1, 0),
            stmt(ret, libc::SECCOMP_RET_KILL_PROCESS),
            stmt(load, 0),
        ];
        let allowed = [
            libc::SYS_read,
            libc::SYS_write,
            libc::SYS_close,
            libc::SYS_fstat,
            libc::SYS_lseek,
            libc::SYS_mmap,
            libc::SYS_mprotect,
            libc::SYS_munmap,
            libc::SYS_brk,
            libc::SYS_madvise,
            libc::SYS_futex,
            libc::SYS_clock_gettime,
            libc::SYS_getpid,
            libc::SYS_gettid,
            libc::SYS_rt_sigaction,
            libc::SYS_rt_sigprocmask,
            libc::SYS_rt_sigreturn,
            libc::SYS_sigaltstack,
            libc::SYS_exit,
            libc::SYS_exit_group,
            libc::SYS_getrandom,
            libc::SYS_sched_yield,
            libc::SYS_restart_syscall,
        ];
        for nr in allowed {
            filter.push(jump(nr as u32, 0, 1));
            filter.push(stmt(ret, libc::SECCOMP_RET_ALLOW));
        }
        filter.push(stmt(ret, libc::SECCOMP_RET_ERRNO | libc::EPERM as u32));
        let program = libc::sock_fprog {
            len: filter.len() as u16,
            filter: filter.as_mut_ptr(),
        };
        // SAFETY: prctl receives valid constants and a live sock_fprog whose filter
        // buffer remains allocated for the duration of this synchronous syscall.
        unsafe {
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                bail!(
                    "Cannot set no_new_privs: {}",
                    std::io::Error::last_os_error()
                );
            }
            if libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &program) != 0 {
                bail!(
                    "Cannot install renderer syscall filter: {}",
                    std::io::Error::last_os_error()
                );
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn policy_blocks_files_network_and_processes() {
        if std::env::var_os("METIS_SECCOMP_CHILD").is_some() {
            restrict_worker().unwrap();
            assert_eq!(
                std::fs::read("/etc/passwd").unwrap_err().raw_os_error(),
                Some(libc::EPERM)
            );
            // SAFETY: socket has no pointer arguments and failure leaves no fd.
            let socket = unsafe { libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0) };
            assert_eq!(socket, -1);
            assert_eq!(
                std::io::Error::last_os_error().raw_os_error(),
                Some(libc::EPERM)
            );
            assert!(std::process::Command::new("/bin/true").status().is_err());
            return;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "security::tests::policy_blocks_files_network_and_processes",
                "--nocapture",
            ])
            .env("METIS_SECCOMP_CHILD", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
