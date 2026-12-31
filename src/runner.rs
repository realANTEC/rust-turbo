use anyhow::{Context, Result, bail, ensure};
mod tree;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const STREAM_LIMIT: usize = 1024 * 1024;

#[derive(Debug)]
pub struct Output {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub elapsed_ns: u64,
}

fn read_stream(
    mut stream: impl Read,
    name: &str,
    limit: usize,
    mut log: Option<File>,
) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 16384];
    loop {
        let count = match stream.read(&mut buffer) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            other => other?,
        };
        if count == 0 {
            return Ok(bytes);
        }
        ensure!(
            bytes.len() + count <= limit,
            "{name} exceeded the {} MiB limit",
            limit / STREAM_LIMIT
        );
        if let Some(file) = &mut log {
            file.write_all(&buffer[..count])?;
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
}

pub fn run(command: Command, cwd: &Path, timeout: Duration) -> Result<Output> {
    execute(command, cwd, timeout, STREAM_LIMIT, None)
}

/// Build and profiling output may include a large replay report. Drain stderr
/// into the per-step log as it arrives so interrupted commands leave diagnostics.
pub fn tool(command: Command, cwd: &Path, timeout: Duration, log: Option<&Path>) -> Result<Output> {
    let program = command.get_program().to_owned();
    execute(
        command,
        cwd,
        timeout,
        16 * STREAM_LIMIT,
        log.map(File::create).transpose()?,
    )
    .with_context(|| format!("running {:?} in {}", program, cwd.display()))
}

pub fn query(program: impl AsRef<std::ffi::OsStr>, args: &[&str]) -> Result<Output> {
    let mut command = Command::new(program);
    command.args(args);
    tool(
        command,
        &std::env::current_dir()?,
        Duration::from_secs(30),
        None,
    )
}

fn execute(
    mut command: Command,
    cwd: &Path,
    timeout: Duration,
    limit: usize,
    log: Option<File>,
) -> Result<Output> {
    tree::configure(&mut command);
    command
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let start = Instant::now();
    let mut child = command.spawn().with_context(|| {
        format!(
            "cannot start {:?} in {}",
            command.get_program(),
            cwd.display()
        )
    })?;
    #[cfg(windows)]
    let job = match tree::attach(&child) {
        Ok(job) => job,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error).context("assigning child to a Windows job");
        }
    };
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    let tx_out = tx.clone();
    thread::spawn(move || {
        let _ = tx_out.send((0, read_stream(stdout, "stdout", limit, None)));
    });
    thread::spawn(move || {
        let _ = tx.send((1, read_stream(stderr, "stderr", limit, log)));
    });

    let mut collect = || -> Result<Output> {
        let mut streams = [Vec::new(), Vec::new()];
        for _ in 0..2 {
            let remaining = timeout.saturating_sub(start.elapsed());
            let (id, result) = match rx.recv_timeout(remaining) {
                Ok(event) => event,
                Err(mpsc::RecvTimeoutError::Timeout) => bail!("command exceeded {timeout:?}"),
                Err(mpsc::RecvTimeoutError::Disconnected) => bail!("output reader failed"),
            };
            streams[id] = result?;
        }
        // A child can close both streams before it exits.
        let status = loop {
            ensure!(start.elapsed() <= timeout, "command exceeded {timeout:?}");
            if let Some(status) = child.try_wait()? {
                break status;
            }
            thread::sleep(Duration::from_millis(1));
        };
        let elapsed_ns = u64::try_from(start.elapsed().as_nanos())?;
        ensure!(elapsed_ns > 0, "workload ran below clock resolution");
        let [stdout, stderr] = streams;
        Ok(Output {
            status,
            stdout,
            stderr,
            elapsed_ns,
        })
    };
    let result = collect();
    #[cfg(windows)]
    drop(job);
    if result.is_err() {
        #[cfg(unix)]
        tree::abort(&child);
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(any(unix, windows))]
    fn deadline_cleans_up_descendants_and_preserves_diagnostics() {
        let tmp = crate::workspace::Scratch::new(&std::env::temp_dir()).unwrap();
        let mut cmd = Command::new(if cfg!(windows) { "python" } else { "python3" });
        cmd.args(["-c",r#"import subprocess,sys,time
subprocess.Popen([sys.executable,'-c',"import time,pathlib;time.sleep(1.8);pathlib.Path('leak').touch()"])
print("started",file=sys.stderr,flush=True)
time.sleep(15)"#]);
        let log = tmp.path().join("test.log");
        let error = tool(cmd, tmp.path(), Duration::from_secs(1), Some(&log)).unwrap_err();
        assert!(format!("{error:#}").contains("exceeded"));
        assert!(std::fs::read_to_string(log).unwrap().contains("started"));
        thread::sleep(Duration::from_millis(1400));
        assert!(!tmp.path().join("leak").exists());
    }
}
