//! yt-dlp and everything it starts ends together with the app, also when the app crashes or
//! is ended by force. Windows does that for the processes of a job object as soon as its last
//! handle is closed, and it closes the handles of every ended program. Elsewhere a small
//! shell waits beside each yt-dlp for the end of the app.

#[cfg(windows)]
mod imp {
    use std::{io, mem::size_of, os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle}, ptr::null, sync::OnceLock};

    use tokio::process::Child;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    pub struct Job(OwnedHandle);

    impl Job {
        pub fn new() -> io::Result<Self> {
            // SAFETY: both arguments may be null; the handle is checked and then owned.
            let handle = unsafe { CreateJobObjectW(null(), null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: a new handle that nobody else closes.
            let job = Self(unsafe { OwnedHandle::from_raw_handle(handle) });
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: the pointer and the size describe `limits`, which outlives the call.
            let set = unsafe {
                SetInformationJobObject(
                    job.0.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if set == 0 { Err(io::Error::last_os_error()) } else { Ok(job) }
        }

        /// What `child` starts from now on belongs to the job as well.
        fn add(&self, child: &Child) -> io::Result<()> {
            let Some(process) = child.raw_handle() else { return Ok(()) }; // ended already
            // SAFETY: both handles are open as long as `self` and `child` are borrowed.
            let added = unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), process) };
            if added == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
        }
    }

    /// Nothing has to be held on Windows, the job lives as long as the app.
    pub struct Tied;

    impl Tied {
        pub fn finished(self) {}
    }

    /// Without the job a download still works, it only would not end with a crashed app.
    pub fn end_with_app(child: &Child) -> Tied {
        static JOB: OnceLock<Option<Job>> = OnceLock::new();
        if let Some(job) = JOB.get_or_init(|| Job::new().ok()) {
            let _ = job.add(child);
        }
        Tied
    }

    /// End yt-dlp together with everything it started, such as FFmpeg.
    pub async fn end_tree(pid: u32) -> Result<(), String> {
        let status = crate::hidden_command("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(std::process::Stdio::null())
            .status()
            .await
            .map_err(|e| format!("Proces sa nepodarilo ukončiť: {e}"))?;
        if status.success() { Ok(()) } else { Err("Windows nepotvrdil ukončenie procesu.".into()) }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::time::Duration;

        #[tokio::test(flavor = "current_thread")]
        async fn a_process_ends_when_its_job_is_closed() {
            let job = Job::new().unwrap();
            let mut child = crate::hidden_command("ping").args(["-n", "60", "127.0.0.1"])
                .stdout(std::process::Stdio::null()).kill_on_drop(true).spawn().unwrap();
            job.add(&child).unwrap();
            assert!(child.try_wait().unwrap().is_none());
            drop(job);
            tokio::time::timeout(Duration::from_secs(5), child.wait()).await.expect("still running").unwrap();
        }
    }
}

/// `hidden_command` starts every program as the head of its own group, and FFmpeg or Deno
/// started by it stay in that group.
#[cfg(unix)]
mod imp {
    use std::{io::{self, Write}, os::unix::process::CommandExt, process::{Command, Stdio}, time::Duration};

    use tokio::process::Child;

    /// Waits for a line from the app. When the app ends in any way, its end of the pipe is
    /// closed, the line never comes and the group is ended: kindly first, so yt-dlp removes
    /// its temporary files, then by force.
    const WATCH: &str = r#"read -r line && exit; kill -TERM "-$1"; sleep 2; kill -KILL "-$1""#;

    /// Hold this while the process runs. Dropping it without `finished` ends the whole group.
    pub struct Tied(Option<std::process::Child>);

    impl Tied {
        /// The process has ended by itself, so there is nothing left to watch.
        pub fn finished(self) {
            let Some(mut watch) = self.0 else { return };
            if let Some(mut pipe) = watch.stdin.take() {
                let _ = pipe.write_all(b"\n");
            }
            let _ = watch.wait();
        }
    }

    /// Without the watch a download still works, it only would not end with the app.
    pub fn end_with_app(child: &Child) -> Tied {
        let Some(group) = child.id() else { return Tied(None) }; // ended already
        let watch = Command::new("/bin/sh")
            .args(["-c", WATCH, "watch", &group.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn();
        Tied(watch.ok())
    }

    fn signal(group: u32, signal: i32) -> io::Result<()> {
        let group = i32::try_from(group).map_err(io::Error::other)?;
        // SAFETY: it takes two numbers. A negative one means the group and not one process.
        if unsafe { libc::kill(-group, signal) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    /// End yt-dlp together with everything it started, such as FFmpeg.
    pub async fn end_tree(pid: u32) -> Result<(), String> {
        match signal(pid, libc::SIGTERM) {
            // Ended already. macOS says "not permitted" as long as somebody in the group has
            // ended and nobody has asked how; all in it are ours, so it cannot mean more.
            Err(e) if matches!(e.raw_os_error(), Some(libc::ESRCH | libc::EPERM)) => return Ok(()),
            Err(e) => return Err(format!("Proces sa nepodarilo ukončiť: {e}")),
            Ok(()) => {}
        }
        for _ in 0..20 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            // Signal 0 only asks whether somebody is left.
            if signal(pid, 0).is_err() {
                return Ok(());
            }
        }
        let _ = signal(pid, libc::SIGKILL);
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use tokio::time::{sleep, timeout};

        /// Two processes, like yt-dlp with FFmpeg.
        fn start() -> (Child, u32) {
            let child = crate::hidden_command("/bin/sh").args(["-c", "sleep 60 & sleep 60"]).kill_on_drop(true).spawn().unwrap();
            let pid = child.id().unwrap();
            (child, pid)
        }

        async fn nobody_is_left(mut child: Child, pid: u32) {
            timeout(Duration::from_secs(5), child.wait()).await.expect("still running").unwrap();
            timeout(Duration::from_secs(5), async {
                while signal(pid, 0).is_ok() {
                    sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .expect("its child still runs");
        }

        #[tokio::test(flavor = "current_thread")]
        async fn a_group_ends_when_the_app_does() {
            let (child, pid) = start();
            // All that is left of a crashed app is the closed pipe.
            drop(end_with_app(&child));
            nobody_is_left(child, pid).await;
        }

        #[tokio::test(flavor = "current_thread")]
        async fn a_finished_watch_ends_nobody_and_a_cancelled_group_ends_whole() {
            let (mut child, pid) = start();
            end_with_app(&child).finished();
            sleep(Duration::from_millis(300)).await;
            assert!(child.try_wait().unwrap().is_none());
            let (ended, ()) = tokio::join!(end_tree(pid), nobody_is_left(child, pid));
            ended.unwrap();
            // Once more is no trouble.
            end_tree(pid).await.unwrap();
        }
    }
}

pub use imp::{end_tree, end_with_app};
