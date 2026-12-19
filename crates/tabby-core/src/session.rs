//! PTY-backed sessions: local shells and SSH connections.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use portable_pty::{native_pty_system, Child, ChildKiller, CommandBuilder, MasterPty, PtySize};

use crate::config::{Profile, ProfileKind, TerminalSettings};

/// Live PTY session with a background reader thread.
pub struct PtySession {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    #[allow(dead_code)]
    reader_thread: Option<JoinHandle<()>>,
    child: Box<dyn Child + Send + Sync>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    rx: Receiver<Vec<u8>>,
    pub cols: usize,
    pub rows: usize,
    pub exited: bool,
    pub exit_code: Option<u32>,
    /// Human readable description of what was launched.
    pub command: String,
}

impl PtySession {
    /// Spawn `program` on a new PTY of the given size.
    pub fn spawn(
        program: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
        cwd: Option<&Path>,
        cols: usize,
        rows: usize,
    ) -> Result<Self, String> {
        let cols = cols.max(1) as u16;
        let rows = rows.max(1) as u16;
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("failed to open PTY: {e}"))?;

        let mut cmd = CommandBuilder::new(program);
        for a in args {
            cmd.arg(a);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "tabby-rs");
        cmd.env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"));
        for (k, v) in env {
            cmd.env(k, v);
        }
        if let Some(dir) = cwd {
            if dir.exists() {
                cmd.cwd(dir);
            }
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("failed to spawn `{program}`: {e}"))?;
        // Drop the slave so that EOF is delivered to the master when the child exits.
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("failed to clone PTY reader: {e}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("failed to take PTY writer: {e}"))?;

        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let reader_thread = std::thread::Builder::new()
            .name("tabby-pty-reader".into())
            .spawn(move || {
                let mut buf = [0u8; 16384];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if tx.send(buf[..n].to_vec()).is_err() {
                                break;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| format!("failed to start reader thread: {e}"))?;

        let killer = child.clone_killer();
        let mut command = program.to_string();
        for a in args {
            command.push(' ');
            command.push_str(a);
        }

        Ok(PtySession {
            master: pair.master,
            writer,
            reader_thread: Some(reader_thread),
            child,
            killer,
            rx,
            cols: cols as usize,
            rows: rows as usize,
            exited: false,
            exit_code: None,
            command,
        })
    }

    /// Build and spawn the command described by a profile.
    pub fn spawn_profile(
        profile: &Profile,
        settings: &TerminalSettings,
        cols: usize,
        rows: usize,
    ) -> Result<Self, String> {
        match profile.kind {
            ProfileKind::Local => {
                let shell = profile
                    .shell
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| settings.shell.clone().filter(|s| !s.trim().is_empty()))
                    .unwrap_or_else(default_shell);
                let cwd = profile
                    .cwd
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        settings
                            .working_directory
                            .clone()
                            .filter(|s| !s.trim().is_empty())
                    });
                let cwd_path = cwd.as_ref().map(|c| expand_tilde(c));
                let mut s = Self::spawn(
                    &shell,
                    &profile.args,
                    &profile.env,
                    cwd_path.as_deref(),
                    cols,
                    rows,
                )?;
                s.command = format!("{} {}", shell, profile.args.join(" "));
                Ok(s)
            }
            ProfileKind::Ssh => {
                let host = profile.host.clone().unwrap_or_default();
                if host.trim().is_empty() {
                    return Err(format!("SSH profile `{}` has no host", profile.name));
                }
                let user = profile.user.clone().filter(|u| !u.trim().is_empty());
                let mut args: Vec<String> = vec!["-tt".into()];
                let port = profile.port.unwrap_or(22);
                if port != 22 {
                    args.push("-p".into());
                    args.push(port.to_string());
                }
                if let Some(key) = profile
                    .identity_file
                    .clone()
                    .filter(|k| !k.trim().is_empty())
                {
                    args.push("-i".into());
                    args.push(expand_tilde(&key).to_string_lossy().into_owned());
                }
                for extra in &profile.extra_args {
                    args.push(extra.clone());
                }
                let destination = match user {
                    Some(u) => format!("{u}@{host}"),
                    None => host.clone(),
                };
                args.push(destination);
                let program = ssh_program();
                let mut s = Self::spawn(&program, &args, &profile.env, None, cols, rows)?;
                s.command = format!("{program} {}", args.join(" "));
                Ok(s)
            }
        }
    }

    pub fn write(&mut self, data: &[u8]) -> bool {
        if self.exited {
            return false;
        }
        match self
            .writer
            .write_all(data)
            .and_then(|_| self.writer.flush())
        {
            Ok(()) => true,
            Err(_) => {
                self.exited = true;
                false
            }
        }
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        let _ = self.master.resize(PtySize {
            rows: rows.min(u16::MAX as usize) as u16,
            cols: cols.min(u16::MAX as usize) as u16,
            pixel_width: 0,
            pixel_height: 0,
        });
    }

    /// Drain all output produced so far without blocking.
    pub fn poll(&mut self) -> Vec<Vec<u8>> {
        let mut chunks = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(chunk) => chunks.push(chunk),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.exited = true;
                    break;
                }
            }
        }
        chunks
    }

    /// Non-blocking exit check. Returns the exit code exactly once, when the
    /// child has been reaped; later calls return `None` so callers do not
    /// report the same exit on every frame.
    pub fn check_exit(&mut self) -> Option<u32> {
        if self.exit_code.is_some() {
            return None;
        }
        if let Ok(Some(status)) = self.child.try_wait() {
            self.exited = true;
            let code = status.exit_code();
            self.exit_code = Some(code);
            return Some(code);
        }
        None
    }

    pub fn kill(&mut self) {
        let _ = self.killer.kill();
        self.exited = true;
    }

    /// Synchronously wait (with timeout) until the session has exited.
    /// Primarily useful for tests and headless operation.
    pub fn wait_for_exit(&mut self, timeout: Duration) -> Option<u32> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if let Some(code) = self.check_exit() {
                return Some(code);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        if !self.exited {
            let _ = self.killer.kill();
        }
    }
}

pub fn expand_tilde(path: &str) -> std::path::PathBuf {
    if path == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    std::path::PathBuf::from(path)
}

/// The SSH client binary used for SSH profiles. OpenSSH ships with Windows 10+,
/// macOS and every major Linux distribution, so profiles get full agent/config
/// support for free.
pub fn ssh_program() -> String {
    if cfg!(windows) {
        "ssh.exe".into()
    } else {
        "ssh".into()
    }
}

/// Detect the user's default shell.
pub fn default_shell() -> String {
    if cfg!(windows) {
        if let Ok(pwsh) = which("pwsh.exe") {
            return pwsh;
        }
        if let Ok(ps) = which("powershell.exe") {
            return ps;
        }
        return std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into());
    }
    if let Ok(shell) = std::env::var("SHELL") {
        if !shell.trim().is_empty() && Path::new(&shell).exists() {
            return shell;
        }
    }
    for cand in ["/bin/bash", "/bin/zsh", "/bin/fish", "/bin/sh"] {
        if Path::new(cand).exists() {
            return cand.to_string();
        }
    }
    "/bin/sh".into()
}

/// Minimal `which` implementation for Windows shell detection.
fn which(name: &str) -> Result<String, ()> {
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&OsString::from(path)) {
            let full = dir.join(name);
            if full.exists() {
                return Ok(full.to_string_lossy().into_owned());
            }
        }
    }
    Err(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn spawns_command_and_streams_output() {
        let mut s = PtySession::spawn(
            "/bin/sh",
            &["-c".into(), "printf 'hi there'; exit 3".into()],
            &BTreeMap::new(),
            None,
            40,
            10,
        )
        .expect("spawn sh");
        let mut out = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            for chunk in s.poll() {
                out.extend_from_slice(&chunk);
            }
            if out.windows(2).any(|w| w == b"re") && s.check_exit().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("hi there"), "output was: {text:?}");
        assert_eq!(s.exit_code, Some(3));
    }

    #[cfg(unix)]
    #[test]
    fn interactive_shell_accepts_input() {
        let mut s = PtySession::spawn("/bin/sh", &[], &BTreeMap::new(), None, 80, 24).unwrap();
        assert!(s.write(b"echo TABBY_RS_OK\n"));
        let mut out = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            for chunk in s.poll() {
                out.extend_from_slice(&chunk);
            }
            if String::from_utf8_lossy(&out).contains("TABBY_RS_OK") {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(String::from_utf8_lossy(&out).contains("TABBY_RS_OK"));
        drop(s);
    }

    #[cfg(unix)]
    #[test]
    fn spawn_profile_local_with_cwd_and_env() {
        let mut profile = Profile::local("test");
        profile.shell = Some("/bin/sh".into());
        profile.args = vec![
            "-c".into(),
            "printf '%s:%s' \"$MYVAR\" \"$(basename \"$PWD\")\"".into(),
        ];
        profile.cwd = Some("/tmp".into());
        profile.env.insert("MYVAR".into(), "v42".into());
        let mut s =
            PtySession::spawn_profile(&profile, &TerminalSettings::default(), 60, 10).unwrap();
        let mut out = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            for chunk in s.poll() {
                out.extend_from_slice(&chunk);
            }
            if String::from_utf8_lossy(&out).contains("v42:tmp") {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(String::from_utf8_lossy(&out).contains("v42:tmp"));
    }

    #[test]
    fn default_shell_is_not_empty() {
        assert!(!default_shell().trim().is_empty());
    }

    #[test]
    fn tilde_expansion() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(expand_tilde("~/foo"), home.join("foo"));
        assert_eq!(
            expand_tilde("/abs/path"),
            std::path::PathBuf::from("/abs/path")
        );
    }
}
