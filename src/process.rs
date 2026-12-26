use crate::error::{Error, Result};
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;
use wait_timeout::ChildExt;

pub struct Output {
    pub stdout: Vec<u8>,
}

pub fn run_bounded(
    program: &str,
    args: &[&str],
    timeout: Duration,
    output_limit: usize,
) -> Result<Output> {
    let parent_pid = unsafe { libc::getpid() };
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::getppid() != parent_pid {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Interrupted,
                    "parent exited before child setup completed",
                ));
            }
            Ok(())
        });
    }
    let mut child = command
        .spawn()
        .map_err(|source| command_error(program, source.to_string()))?;
    let stdout = child
        .stdout
        .take()
        .expect("piped child stdout must be available");
    let stderr = child
        .stderr
        .take()
        .expect("piped child stderr must be available");
    let stdout_reader = thread::spawn(move || read_capped(stdout, output_limit));
    let stderr_reader = thread::spawn(move || read_capped(stderr, output_limit));

    let wait_result = child.wait_timeout(timeout);
    let status = match wait_result {
        Err(source) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err(command_error(program, source.to_string()));
        }
        Ok(Some(status)) => status,
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err(command_error(
                program,
                format!("timed out after {} ms", timeout.as_millis()),
            ));
        }
    };

    let stdout = join_reader(program, "stdout", stdout_reader)?;
    let stderr = join_reader(program, "stderr", stderr_reader)?;
    if stdout.len() > output_limit || stderr.len() > output_limit {
        return Err(command_error(
            program,
            format!("output exceeded {output_limit} bytes"),
        ));
    }
    if !status.success() {
        let message = String::from_utf8_lossy(&stderr).trim().to_owned();
        return Err(command_error(
            program,
            if message.is_empty() {
                format!("exited with {status}")
            } else {
                message
            },
        ));
    }
    Ok(Output { stdout })
}

fn read_capped(reader: impl Read, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(limit.min(8192));
    reader.take((limit + 1) as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn join_reader(
    program: &str,
    stream: &str,
    reader: thread::JoinHandle<std::io::Result<Vec<u8>>>,
) -> Result<Vec<u8>> {
    reader
        .join()
        .map_err(|_| command_error(program, format!("{stream} reader panicked")))?
        .map_err(|source| command_error(program, format!("unable to read {stream}: {source}")))
}

fn command_error(program: &str, message: String) -> Error {
    Error::Command {
        program: program.into(),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn fv_reader_prefix() {
        let bytes: Vec<_> = (0..=255).collect();
        for length in 0..=bytes.len() {
            for limit in 0..=bytes.len() {
                let mut reader = &bytes[..length];
                let prefix = read_capped(&mut reader, limit).unwrap();
                let consumed = length.min(limit) + usize::from(length > limit);
                assert_eq!(prefix, bytes[..consumed]);
                assert_eq!(reader, &bytes[consumed..length]);
            }
        }
    }

    #[test]
    fn output_is_capped() {
        let error = run_bounded("/usr/bin/printf", &["123456789"], Duration::from_secs(1), 8)
            .err()
            .expect("oversized output must fail");
        assert!(error.to_string().contains("output exceeded 8 bytes"));
    }

    #[test]
    fn timeout_kills_and_reaps_the_child() {
        let started = Instant::now();
        let error = run_bounded("/usr/bin/sleep", &["10"], Duration::from_millis(40), 64)
            .err()
            .expect("slow child must fail");
        assert!(error.to_string().contains("timed out"));
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
