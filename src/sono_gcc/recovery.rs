//! Recovery from a crash of compiled code. Native code cannot be recovered
//! inside the process that ran it, so the command line renders in a child
//! process and the desktop app remembers a crash for the next start.

use anyhow::{Context, Result};
use sha1::{Digest, Sha1};
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
};

/// Set in a supervised child. [`INTERPRET`] makes it render without Sono-GCC.
const ROLE: &str = "SONO_GCC_SUPERVISED";
const COMPILED: &str = "compiled";
const INTERPRET: &str = "interpreter";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Start a child and watch it.
    Supervisor,
    /// Render as asked.
    Compiled,
    /// The compiled child crashed: render on the interpreter.
    Interpreter,
}

pub fn role() -> Role {
    match std::env::var(ROLE).as_deref() {
        Ok(COMPILED) => Role::Compiled,
        Ok(INTERPRET) => Role::Interpreter,
        _ => Role::Supervisor,
    }
}

/// Whether a process ended by faulting, as opposed to finishing, reporting an
/// error or being stopped by someone.
fn crashed(status: ExitStatus) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        // SIGILL, SIGTRAP, SIGABRT, SIGBUS, SIGFPE, SIGSEGV on Linux.
        status
            .signal()
            .is_some_and(|signal| matches!(signal, 4..=8 | 11))
    }
    #[cfg(windows)]
    {
        const CONTROL_C: u32 = 0xC000_013A;
        status
            .code()
            .map(|code| code as u32)
            .is_some_and(|code| code >= 0xC000_0000 && code != CONTROL_C)
    }
}

/// Run `start(COMPILED)`, and `start(INTERPRET)` if that one crashes.
fn retry_on_crash(mut start: impl FnMut(&str) -> Result<ExitStatus>) -> Result<ExitStatus> {
    let status = start(COMPILED)?;
    if !crashed(status) {
        return Ok(status);
    }
    eprintln!(
        "Sono-GCC: the render process crashed ({status}); restarting it on the Sono VM interpreter"
    );
    start(INTERPRET)
}

/// Run this command line again in a child process, restarting it on the
/// interpreter if compiled code crashes it. Returns the exit code to use.
pub fn supervise() -> Result<i32> {
    let executable = std::env::current_exe().context("cannot find the renderer executable")?;
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    // Ctrl+C reaches the child too, which cancels cleanly; outlive it.
    ignore_interrupts();
    let status = retry_on_crash(|role| {
        let mut command = Command::new(&executable);
        command.args(&arguments).env(ROLE, role);
        run_tied_to_this_process(command)
    })?;
    Ok(status.code().unwrap_or(1))
}

fn ignore_interrupts() {
    let _ = std::thread::Builder::new()
        .name("sono-gcc-supervisor".into())
        .spawn(|| {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async { while tokio::signal::ctrl_c().await.is_ok() {} });
        });
}

/// Run `command` to completion; it does not outlive this process.
fn run_tied_to_this_process(mut command: Command) -> Result<ExitStatus> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: `prctl` is async-signal-safe and touches only this child.
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
    }
    let mut child = command.spawn().context("cannot start the render process")?;
    #[cfg(windows)]
    let _job = job::KillOnClose::holding(&child);
    child.wait().context("cannot wait for the render process")
}

#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        },
    };

    /// A job that ends its processes when its last handle closes, including
    /// when the owner is terminated.
    pub(super) struct KillOnClose(HANDLE);

    impl KillOnClose {
        /// `None` if the system refuses; the render then runs untied.
        pub(super) fn holding(child: &std::process::Child) -> Option<Self> {
            // SAFETY: the handles are valid for these calls, and the limit
            // structure is initialised and passed with its own size.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return None;
                }
                let job = Self(job);
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let set = SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&limits).cast(),
                    std::mem::size_of_val(&limits) as u32,
                );
                (set != 0 && AssignProcessToJobObject(job.0, child.as_raw_handle()) != 0)
                    .then_some(job)
            }
        }
    }

    impl Drop for KillOnClose {
        fn drop(&mut self) {
            // SAFETY: the handle came from `CreateJobObjectW` and is closed once.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

/// A file held locked while compiled code may run for one engine. It is removed
/// on a normal release, so an unlocked one means the process died.
pub struct CrashMarker {
    engine: PathBuf,
    path: PathBuf,
    file: Option<File>,
}

fn marker_path(directory: &Path, engine: &Path) -> PathBuf {
    let name = hex::encode(Sha1::digest(engine.as_os_str().as_encoded_bytes()));
    directory.join(format!("{name}.running"))
}

/// Where the desktop app keeps its markers.
pub fn marker_directory() -> PathBuf {
    crate::store_paths::cache_root().join("sono-gcc-running")
}

/// Whether the last run with compiled code for `engine` died. Forgets it.
pub fn take_crashed(directory: &Path, engine: &Path) -> bool {
    let path = marker_path(directory, engine);
    let Ok(file) = OpenOptions::new().write(true).open(&path) else {
        return false;
    };
    // Locked: another instance is running this engine now.
    if file.try_lock().is_err() {
        return false;
    }
    drop(file);
    std::fs::remove_file(path).is_ok()
}

impl CrashMarker {
    pub fn arm(directory: &Path, engine: &Path) -> Self {
        let path = marker_path(directory, engine);
        let _ = std::fs::create_dir_all(directory);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .ok()
            .filter(|file| file.try_lock().is_ok());
        Self {
            engine: engine.to_owned(),
            path,
            file,
        }
    }

    pub fn engine(&self) -> &Path {
        &self.engine
    }
}

impl Drop for CrashMarker {
    fn drop(&mut self) {
        // Only the holder of the lock removes the file.
        if let Some(file) = self.file.take() {
            drop(file);
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exit(code: u32) -> ExitStatus {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            ExitStatus::from_raw((code as i32) << 8)
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::ExitStatusExt;
            ExitStatus::from_raw(code)
        }
    }

    fn fault() -> ExitStatus {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            ExitStatus::from_raw(11)
        }
        #[cfg(windows)]
        {
            exit(0xC000_0005)
        }
    }

    /// A child that really faults, to check `crashed` against the system.
    #[test]
    fn a_child_that_aborts_counts_as_crashed_and_one_that_fails_does_not() {
        let run = |how: &str| {
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "sono_gcc::recovery::tests::child_to_order"])
                .env("SONO_TEST_CHILD", how)
                .output()
                .unwrap()
                .status
        };
        assert!(crashed(run("abort")));
        assert!(!crashed(run("fail")));
        assert!(!crashed(run("succeed")));
    }

    #[test]
    fn child_to_order() {
        match std::env::var("SONO_TEST_CHILD").as_deref() {
            Ok("abort") => std::process::abort(),
            Ok("fail") => std::process::exit(1),
            _ => {}
        }
    }

    #[test]
    fn only_a_crash_restarts_on_the_interpreter() {
        let roles = |first: ExitStatus| {
            let mut seen = Vec::new();
            let last = retry_on_crash(|role| {
                seen.push(role.to_owned());
                Ok(if role == COMPILED { first } else { exit(0) })
            })
            .unwrap();
            (seen, last)
        };
        assert_eq!(roles(exit(0)).0, [COMPILED]);
        assert_eq!(roles(exit(130)), (vec![COMPILED.to_owned()], exit(130)));
        assert_eq!(
            roles(fault()),
            (vec![COMPILED.to_owned(), INTERPRET.to_owned()], exit(0))
        );
    }

    #[test]
    fn a_marker_left_behind_is_reported_once() {
        let directory = tempfile::tempdir().unwrap();
        let engine = Path::new("engine.zip");
        let marker = CrashMarker::arm(directory.path(), engine);
        assert!(!take_crashed(directory.path(), engine), "still running");
        drop(marker);
        assert!(!take_crashed(directory.path(), engine), "released normally");
        // What a process that died leaves: the file, unlocked.
        File::create(marker_path(directory.path(), engine)).unwrap();
        assert!(take_crashed(directory.path(), engine));
        assert!(!take_crashed(directory.path(), engine));
    }
}
