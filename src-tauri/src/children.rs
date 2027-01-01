//! yt-dlp and everything it starts ends together with the app, also when the app crashes
//! or is ended in Task Manager. Windows does that for the processes of a job object as
//! soon as its last handle is closed, and it closes the handles of every ended program.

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
        pub fn add(&self, child: &Child) -> io::Result<()> {
            let Some(process) = child.raw_handle() else { return Ok(()) }; // ended already
            // SAFETY: both handles are open as long as `self` and `child` are borrowed.
            let added = unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), process) };
            if added == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
        }
    }

    /// Without the job a download still works, it only would not end with a crashed app.
    pub fn end_with_app(child: &Child) {
        static JOB: OnceLock<Option<Job>> = OnceLock::new();
        if let Some(job) = JOB.get_or_init(|| Job::new().ok()) {
            let _ = job.add(child);
        }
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

#[cfg(windows)]
pub use imp::end_with_app;

/// Other systems have no job objects.
#[cfg(not(windows))]
pub fn end_with_app(_child: &tokio::process::Child) {}
