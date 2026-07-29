//! Process lifecycle for the underlying VPN client (currently `gpclient`).
//!
//! This module only knows how to spawn/kill a child process and stream its
//! output line-by-line — it has no idea what the lines *mean*. That
//! interpretation lives in `manager.rs`, so a future `openconnect`/AnyConnect
//! backend can reuse this without dragging gpclient-specific parsing along.

use std::process::Stdio;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc::UnboundedSender;

#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    #[error("failed to spawn process: {0}")]
    Spawn(#[source] std::io::Error),
    #[error("process exited unexpectedly (code: {0:?})")]
    UnexpectedExit(Option<i32>),
}

/// A running `gpclient` (or future provider) child process, with its
/// stdout/stderr streamed line-by-line to a channel.
pub struct ManagedProcess {
    child: Child,
}

impl ManagedProcess {
    /// Spawn `sudo -E gpclient connect --browser <browser> <portal>`.
    ///
    /// `sudo -E` is required because setting up the tunnel interface and
    /// routes needs root, while `-E` preserves the calling user's
    /// environment (needed for `--browser default` to resolve correctly,
    /// and for `DISPLAY`/`XAUTHORITY` if a browser needs to be launched).
    ///
    /// IMPORTANT — this assumes `sudo` can authenticate non-interactively.
    /// A GUI-spawned child has no controlling TTY, so a plain password
    /// prompt from `sudo` will simply hang forever. In practice this means
    /// either:
    ///   - a NOPASSWD sudoers rule scoped to the `gpclient` binary, e.g.
    ///     `youruser ALL=(root) NOPASSWD: /usr/bin/gpclient connect *`, or
    ///   - `sudo -A` with `SUDO_ASKPASS` pointing at a GUI askpass helper.
    /// Neither is implemented here (out of scope per the spec's non-goals),
    /// but it's worth deciding on before shipping — otherwise "Connecting"
    /// will just hang with no visible error.
    pub fn spawn_connect(
        portal: &str,
        browser: &str,
        line_tx: UnboundedSender<String>,
    ) -> Result<Self, ProcessError> {
        let mut cmd = Command::new("sudo");
        cmd.args([
            "-E",
            "gpclient",
            "-v",
            "connect",
            "--browser",
            browser,
            portal,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

        let mut child = cmd.spawn().map_err(ProcessError::Spawn)?;
        Self::pipe_output(&mut child, line_tx);

        Ok(Self { child })
    }

    /// Run `sudo gpclient disconnect` to completion. Unlike `connect`, this
    /// is a one-shot command rather than a long-lived process.
    pub async fn run_disconnect(line_tx: UnboundedSender<String>) -> Result<(), ProcessError> {
        let mut cmd = Command::new("sudo");
        cmd.args(["gpclient", "disconnect"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(ProcessError::Spawn)?;
        Self::pipe_output(&mut child, line_tx);

        let status = child.wait().await.map_err(ProcessError::Spawn)?;
        if !status.success() {
            return Err(ProcessError::UnexpectedExit(status.code()));
        }
        Ok(())
    }

    fn pipe_output(child: &mut Child, line_tx: UnboundedSender<String>) {
        if let Some(stdout) = child.stdout.take() {
            let tx = line_tx.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let _ = tx.send(line);
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let _ = line_tx.send(line);
                }
            });
        }
    }

    /// Resolves once the connect process exits — normal operation never
    /// awaits this while "Connected"; it's polled alongside output parsing
    /// in `manager.rs` so an unexpected exit (crash, network drop) is
    /// noticed immediately rather than only on the next UI interaction.
    pub async fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        self.child.wait().await
    }

    /// Forcibly terminate the connect process. Real teardown of the tunnel
    /// itself is still done via `run_disconnect` — `gpclient` needs to run
    /// its own cleanup rather than being killed out from under it, so this
    /// is only used as a last resort (e.g. disconnect reported an error but
    /// we still need to drop our handle).
    pub async fn kill(&mut self) -> std::io::Result<()> {
        self.child.kill().await
    }
}
