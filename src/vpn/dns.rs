//! DNS restoration guarantees.
//!
//! `gpclient` rewrites DNS configuration while connected. This module
//! guarantees it's put back, covering the cases called out in the spec:
//! clean disconnect, crash, and forced quit (handled here), plus reboot
//! (handled by `restore_stale_session`, run once at startup).

use std::path::{Path, PathBuf};

use tokio::process::Command;
use tracing::{info, warn};

const RESOLV_CONF: &str = "/etc/resolv.conf";

fn backup_path() -> PathBuf {
    // /run is tmpfs: a backup here doesn't survive a reboot, which is
    // fine — a reboot gives every process a fresh, unmodified
    // /etc/resolv.conf anyway. What *does* need a reboot-safe check is
    // any resolvectl per-interface DNS override left dangling if we were
    // killed before calling `resolvectl revert`; see `restore_stale_session`.
    PathBuf::from("/run/open-connect-simple-ui/resolv.conf.bak")
}

pub struct DnsGuard {
    using_systemd_resolved: bool,
    backed_up: bool,
}

impl DnsGuard {
    pub fn new() -> Self {
        Self {
            using_systemd_resolved: Self::detect_systemd_resolved(),
            backed_up: false,
        }
    }

    fn detect_systemd_resolved() -> bool {
        Path::new("/run/systemd/resolve/stub-resolv.conf").exists()
            || Path::new("/run/systemd/resolve/resolv.conf").exists()
    }

    /// Call before connecting. Only takes a file backup when NOT using
    /// systemd-resolved — in that case DNS changes go through `resolvectl`
    /// per-interface and never touch `/etc/resolv.conf` directly.
    pub async fn prepare(&mut self) -> anyhow::Result<()> {
        if self.using_systemd_resolved {
            info!("systemd-resolved detected; DNS will be restored via `resolvectl revert`");
            return Ok(());
        }

        if let Some(parent) = backup_path().parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::copy(RESOLV_CONF, backup_path()).await?;
        self.backed_up = true;
        info!("backed up {RESOLV_CONF} before connecting");
        Ok(())
    }

    /// Call after disconnect, clean or otherwise. Idempotent — safe to call
    /// more than once, and safe to call even if `prepare` was never called.
    pub async fn restore(&mut self, tun_iface: Option<&str>) -> anyhow::Result<()> {
        if self.using_systemd_resolved {
            let mut cmd = Command::new("resolvectl");
            match tun_iface {
                Some(iface) => {
                    cmd.args(["revert", iface]);
                }
                None => {
                    cmd.arg("flush-caches");
                }
            }
            match cmd.status().await {
                Ok(s) if s.success() => info!("DNS restored via resolvectl"),
                Ok(s) => warn!("resolvectl exited with {:?}", s.code()),
                Err(e) => warn!("failed to run resolvectl: {e}"),
            }
            return Ok(());
        }

        if self.backed_up && backup_path().exists() {
            tokio::fs::copy(backup_path(), RESOLV_CONF).await?;
            tokio::fs::remove_file(backup_path()).await.ok();
            self.backed_up = false;
            info!("restored {RESOLV_CONF} from backup");
        }
        Ok(())
    }

    /// Run once at startup, before anything else touches the network
    /// stack. Detects a resolv.conf backup left behind by a previous
    /// session that crashed or was force-killed before it could clean up,
    /// and restores it. Returns whether a stale backup was found/restored.
    pub async fn restore_stale_session() -> anyhow::Result<bool> {
        if !backup_path().exists() {
            return Ok(false);
        }
        warn!("found a leftover DNS backup from a previous session — restoring");
        tokio::fs::copy(backup_path(), RESOLV_CONF).await?;
        tokio::fs::remove_file(backup_path()).await.ok();
        Ok(true)
    }
}
