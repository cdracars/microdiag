use crate::actions::{Check, CommandSpec};
use anyhow::{Context, Result};
use serde::Serialize;
use std::{
    io::Read,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const OUTPUT_LIMIT: usize = 16 * 1024;

#[derive(Debug, Serialize)]
pub struct Observation {
    pub check: Check,
    pub command: CommandSpec,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub elapsed_ms: u128,
    pub stdout: String,
    pub stderr: String,
    pub output_truncated: bool,
}

impl Observation {
    pub fn successful(&self) -> bool {
        self.exit_code == Some(0) && !self.timed_out
    }
}

fn read_capped(mut pipe: impl Read) -> std::io::Result<(Vec<u8>, bool)> {
    let mut kept = Vec::new();
    let mut buffer = [0; 4096];
    let mut truncated = false;
    loop {
        let n = pipe.read(&mut buffer)?;
        if n == 0 {
            return Ok((kept, truncated));
        }
        let take = n.min(OUTPUT_LIMIT.saturating_sub(kept.len()));
        kept.extend_from_slice(&buffer[..take]);
        truncated |= take < n;
    }
}

fn decode(bytes: &[u8]) -> String {
    // wsl.exe --list emits UTF-16LE when its output is redirected.
    let utf16 = bytes.starts_with(&[0xff, 0xfe])
        || bytes
            .iter()
            .skip(1)
            .step_by(2)
            .take(50)
            .filter(|&&b| b == 0)
            .count()
            > 4;
    let text = if utf16 {
        String::from_utf16_lossy(
            &bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect::<Vec<_>>(),
        )
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    // Escape terminal controls. Command output must not change terminal state.
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect::<String>()
        .trim_start_matches('\u{feff}')
        .trim()
        .to_string()
}

pub fn run(check: Check, spec: CommandSpec, timeout: Duration) -> Result<Observation> {
    let started = Instant::now();
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("cannot start {}", spec.program))?;
    #[cfg(windows)]
    let job = match job::Job::assign(&child) {
        Ok(job) => job,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
    };
    let out = child.stdout.take().context("stdout pipe missing")?;
    let err = child.stderr.take().context("stderr pipe missing")?;
    let out_thread = thread::spawn(move || read_capped(out));
    let err_thread = thread::spawn(move || read_capped(err));
    let mut timed_out = false;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() >= timeout {
            timed_out = true;
            #[cfg(windows)]
            job.terminate();
            #[cfg(unix)]
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGKILL);
            }
            let _ = child.kill();
            break child.wait()?;
        }
        thread::sleep(Duration::from_millis(20));
    };
    // Kill descendants that retained a pipe after their parent exited.
    #[cfg(windows)]
    drop(job);
    #[cfg(unix)]
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    let (stdout, out_truncated) = out_thread
        .join()
        .map_err(|_| anyhow::anyhow!("stdout reader panicked"))??;
    let (stderr, err_truncated) = err_thread
        .join()
        .map_err(|_| anyhow::anyhow!("stderr reader panicked"))??;
    Ok(Observation {
        check,
        command: spec,
        exit_code: status.code(),
        timed_out,
        elapsed_ms: started.elapsed().as_millis(),
        stdout: decode(&stdout),
        stderr: decode(&stderr),
        output_truncated: out_truncated || err_truncated,
    })
}

#[cfg(windows)]
mod job {
    use anyhow::{Context, Result};
    use std::{os::windows::io::AsRawHandle, process::Child};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::JobObjects::*,
    };

    pub struct Job(HANDLE);
    impl Job {
        pub fn assign(child: &Child) -> Result<Self> {
            // A private kill-on-close job bounds the lifetime of each diagnostic tree.
            unsafe {
                let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if h.is_null() {
                    return Err(std::io::Error::last_os_error())
                        .context("cannot create diagnostic job");
                }
                let job = Self(h);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of_val(&info) as u32,
                ) == 0
                    || AssignProcessToJobObject(h, child.as_raw_handle()) == 0
                {
                    return Err(std::io::Error::last_os_error())
                        .context("cannot contain diagnostic process");
                }
                Ok(job)
            }
        }
        pub fn terminate(&self) {
            unsafe {
                TerminateJobObject(self.0, 124);
            }
        }
    }
    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn output_is_capped_and_controls_are_removed() {
        let (bytes, truncated) = read_capped(&vec![b'a'; OUTPUT_LIMIT * 4][..]).unwrap();
        assert_eq!(bytes.len(), OUTPUT_LIMIT);
        assert!(truncated);
        assert_eq!(decode(b"ok\x1b[31m\r\n"), "ok[31m");
        let b: Vec<u8> = "Ubuntu\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(decode(&b), "Ubuntu");
    }
    #[test]
    fn timeout_kills_process_tree_and_drains_pipes() {
        let spec = if cfg!(windows) {
            CommandSpec {
                program: "powershell.exe".into(),
                args: vec![
                    "-NoProfile".into(),
                    "-Command".into(),
                    "Start-Sleep -Seconds 30".into(),
                ],
            }
        } else {
            CommandSpec {
                program: "sh".into(),
                args: vec!["-c".into(), "sleep 30".into()],
            }
        };
        let r = run(Check::System, spec, Duration::from_millis(250)).unwrap();
        assert!(r.timed_out);
        assert!(r.elapsed_ms < 5000);
    }
}
