//! Orchestrates gpclient's lifecycle, connection-state detection, and DNS
//! guarantees behind a single, provider-agnostic API.
//!
//! The UI talks *only* to `VpnManager` — never to `process`/`dns` directly,
//! and never execs `gpclient` itself. That boundary is what makes it
//! possible to add native `openconnect`/AnyConnect support later purely by
//! writing a new `VpnProvider` impl, without touching the UI.
//!
//! Note on the spec's `trait VpnProvider { fn connect(); fn disconnect();
//! fn status(); }` sketch: this impl drops `status()` from the trait itself.
//! Status is tracked centrally here (`ConnectionState`, derived from parsing
//! each provider's output) rather than polled per-provider, since a provider
//! reporting its own status independently of the manager risks the two
//! disagreeing. `connect`/`disconnect` are kept as the extension point.

use std::sync::Arc;
use std::time::Instant;

use regex::Regex;
use tokio::process::Command;
use tokio::sync::{broadcast, mpsc, Mutex, RwLock};
use tracing::{error, info, warn};

use crate::config::Config;
use crate::vpn::dns::DnsGuard;
use crate::vpn::process::ManagedProcess;
use crate::vpn::state::{ConnectedInfo, ConnectionState, NotificationKind, VpnEvent};

/// Provider-agnostic VPN backend. `gpclient` is the only implementation
/// today; `openconnect`/AnyConnect can be added later without touching the
/// UI or `VpnManager`'s public API.
#[async_trait::async_trait]
pub trait VpnProvider: Send + Sync {
    async fn connect(
        &self,
        portal: &str,
        browser: &str,
        line_tx: mpsc::UnboundedSender<String>,
    ) -> anyhow::Result<ManagedProcess>;

    async fn disconnect(&self, line_tx: mpsc::UnboundedSender<String>) -> anyhow::Result<()>;
}

/// `gpclient` implementation of [`VpnProvider`].
pub struct GpClientProvider;

#[async_trait::async_trait]
impl VpnProvider for GpClientProvider {
    async fn connect(
        &self,
        portal: &str,
        browser: &str,
        line_tx: mpsc::UnboundedSender<String>,
    ) -> anyhow::Result<ManagedProcess> {
        Ok(ManagedProcess::spawn_connect(portal, browser, line_tx)?)
    }

    async fn disconnect(&self, line_tx: mpsc::UnboundedSender<String>) -> anyhow::Result<()> {
        ManagedProcess::run_disconnect(line_tx).await?;
        Ok(())
    }
}

pub struct VpnManager {
    config: Arc<RwLock<Config>>,
    state: Arc<RwLock<ConnectionState>>,
    process: Arc<Mutex<Option<ManagedProcess>>>,
    dns: Arc<Mutex<DnsGuard>>,
    provider: Arc<dyn VpnProvider>,
    events_tx: broadcast::Sender<VpnEvent>,
}

impl VpnManager {
    pub fn new(config: Config) -> Self {
        let (events_tx, _) = broadcast::channel(256);
        Self {
            config: Arc::new(RwLock::new(config)),
            state: Arc::new(RwLock::new(ConnectionState::Disconnected)),
            process: Arc::new(Mutex::new(None)),
            dns: Arc::new(Mutex::new(DnsGuard::new())),
            provider: Arc::new(GpClientProvider),
            events_tx,
        }
    }

    /// Subscribe to the event stream. Call once per UI component (main
    /// window, tray, notifications) — `broadcast` fans the same events out
    /// to every subscriber independently, so nobody polls state.
    pub fn subscribe(&self) -> broadcast::Receiver<VpnEvent> {
        self.events_tx.subscribe()
    }

    pub async fn current_state(&self) -> ConnectionState {
        self.state.read().await.clone()
    }

    pub async fn update_portal(&self, portal: &str) -> anyhow::Result<()> {
        let mut cfg = self.config.read().await.clone();
        cfg.portal = portal.trim().to_string();
        cfg.save()?;
        *self.config.write().await = cfg;
        Ok(())
    }

    /// Run once at startup, before anything else touches the network stack.
    pub async fn recover_stale_session(&self) {
        match DnsGuard::restore_stale_session().await {
            Ok(true) => {
                info!("restored DNS left over from a previous session");
                self.emit(VpnEvent::Notify(NotificationKind::DnsRestored));
            }
            Ok(false) => {}
            Err(e) => error!("failed checking for a stale DNS backup: {e}"),
        }
    }

    fn emit(&self, event: VpnEvent) {
        // `send` only errors when there are zero receivers (e.g. very early
        // at startup, before the UI has subscribed) — safe to ignore.
        let _ = self.events_tx.send(event);
    }

    async fn set_state(&self, state: ConnectionState) {
        *self.state.write().await = state.clone();
        self.emit(VpnEvent::StateChanged(state));
    }

    pub async fn connect(&self) {
        if !self.current_state().await.can_connect() {
            warn!("connect() called while not in a connectable state; ignoring");
            return;
        }

        let (portal, browser, restore_dns) = {
            let cfg = self.config.read().await;
            (cfg.portal.clone(), cfg.browser.clone(), cfg.restore_dns)
        };

        if restore_dns {
            if let Err(e) = self.dns.lock().await.prepare().await {
                warn!("failed to prepare DNS backup: {e}");
            }
        }

        self.set_state(ConnectionState::Connecting).await;

        let (line_tx, line_rx) = mpsc::unbounded_channel::<String>();

        let process = match self.provider.connect(&portal, &browser, line_tx).await {
            Ok(p) => p,
            Err(e) => {
                error!("failed to launch gpclient: {e}");
                self.set_state(ConnectionState::Failed(e.to_string())).await;
                self.emit(VpnEvent::Notify(NotificationKind::ConnectionFailed));
                return;
            }
        };
        *self.process.lock().await = Some(process);

        self.spawn_output_watcher(line_rx, restore_dns);
    }

    /// Parses gpclient's stdout/stderr to drive state transitions and
    /// notifications. The patterns below are best-effort, based on
    /// gpclient's typical log wording — if transitions aren't detected
    /// against your installed gpclient version, adjust these regexes
    /// (or better: capture real log output once and tighten them).
    fn spawn_output_watcher(
        &self,
        mut line_rx: mpsc::UnboundedReceiver<String>,
        restore_dns: bool,
    ) {
        let state_arc = self.state.clone();
        let events_tx = self.events_tx.clone();
        let config = self.config.clone();
        let dns = self.dns.clone();
        let process_arc = self.process.clone();

        tokio::spawn(async move {
            let browser_wait_re =
                Regex::new(r"(?i)waiting for.*browser|opening browser|browser.*authentication")
                    .unwrap();
            let authenticating_re = Regex::new(r"(?i)authenticat").unwrap();
            let connected_re = Regex::new(
                r"(?i)(tunnel (is )?(up|established)|connected successfully|connection established|connected to vpn|esp tunnel connected|vpn tunnel connected|vpn session info)",
            )
            .unwrap();
            let ip_re = Regex::new(
                r"(?i)(?:ip address|ip-address|assigned|virtual ip|inet)\D*(\d{1,3}(?:\.\d{1,3}){3})",
            )
            .unwrap();
            let timeout_re =
                Regex::new(r"(?i)auth(entication)? timeout|timed out waiting").unwrap();
            let hard_fail_re = Regex::new(
                r"(?i)(authentication failed|login failed|failed to|connection failed|error:\s|permission denied|access denied|auth failed|denied by)",
            )
            .unwrap();
            let iface_ip_re =
                Regex::new(r"^\d+:\s+([^\s]+)\s+inet\s+(\d{1,3}(?:\.\d{1,3}){3})/\d+").unwrap();

            let auth_timeout_secs = config.read().await.auth_timeout_secs;
            let deadline = tokio::time::sleep(std::time::Duration::from_secs(auth_timeout_secs));
            tokio::pin!(deadline);
            let mut connect_probe = tokio::time::interval(std::time::Duration::from_secs(2));
            connect_probe.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            let mut pending_vpn_ip: Option<String> = None;

            loop {
                let still_waiting_on_auth = matches!(
                    *state_arc.read().await,
                    ConnectionState::Connecting
                        | ConnectionState::WaitingForBrowserAuth
                        | ConnectionState::Authenticating
                );

                tokio::select! {
                    line = line_rx.recv() => {
                        let Some(line) = line else { break };
                        let _ = events_tx.send(VpnEvent::LogLine(line.clone()));

                        let current = state_arc.read().await.clone();

                        if let Some(caps) = ip_re.captures(&line) {
                            let seen_ip = caps[1].to_string();
                            pending_vpn_ip = Some(seen_ip.clone());

                            if let ConnectionState::Connected(info) = &current {
                                if info.ip.as_deref() != Some(seen_ip.as_str()) {
                                    let mut info = info.clone();
                                    info.ip = Some(seen_ip);
                                    *state_arc.write().await = ConnectionState::Connected(info.clone());
                                    let _ = events_tx.send(VpnEvent::StateChanged(ConnectionState::Connected(info)));
                                }
                                continue;
                            }
                        }

                        if timeout_re.is_match(&line) {
                            *state_arc.write().await = ConnectionState::Failed("Authentication timed out".into());
                            let _ = events_tx.send(VpnEvent::StateChanged(state_arc.read().await.clone()));
                            let _ = events_tx.send(VpnEvent::Notify(NotificationKind::AuthenticationTimeout));
                            break;
                        }

                        if connected_re.is_match(&line) && !matches!(current, ConnectionState::Connected(_)) {
                            let info = ConnectedInfo {
                                since: Instant::now(),
                                ip: ip_re
                                    .captures(&line)
                                    .map(|c| c[1].to_string())
                                    .or_else(|| pending_vpn_ip.clone()),
                            };
                            *state_arc.write().await = ConnectionState::Connected(info.clone());
                            let _ = events_tx.send(VpnEvent::StateChanged(ConnectionState::Connected(info)));
                            let _ = events_tx.send(VpnEvent::Notify(NotificationKind::Connected));
                        } else if browser_wait_re.is_match(&line) && matches!(current, ConnectionState::Connecting) {
                            *state_arc.write().await = ConnectionState::WaitingForBrowserAuth;
                            let _ = events_tx.send(VpnEvent::StateChanged(ConnectionState::WaitingForBrowserAuth));
                        } else if authenticating_re.is_match(&line)
                            && matches!(current, ConnectionState::Connecting | ConnectionState::WaitingForBrowserAuth)
                        {
                            *state_arc.write().await = ConnectionState::Authenticating;
                            let _ = events_tx.send(VpnEvent::StateChanged(ConnectionState::Authenticating));
                        } else if is_failure_line(&line, &hard_fail_re)
                            && !matches!(current, ConnectionState::Connected(_))
                        {
                            *state_arc.write().await = ConnectionState::Failed(line.clone());
                            let _ = events_tx.send(VpnEvent::StateChanged(ConnectionState::Failed(line)));
                            let _ = events_tx.send(VpnEvent::Notify(NotificationKind::ConnectionFailed));
                            break;
                        }
                    }
                    _ = &mut deadline, if still_waiting_on_auth => {
                        *state_arc.write().await = ConnectionState::Failed("Authentication timed out".into());
                        let _ = events_tx.send(VpnEvent::StateChanged(state_arc.read().await.clone()));
                        let _ = events_tx.send(VpnEvent::Notify(NotificationKind::AuthenticationTimeout));
                        break;
                    }
                    _ = connect_probe.tick(), if still_waiting_on_auth => {
                        if let Some(ip) = detect_vpn_ip(&iface_ip_re).await {
                            let info = ConnectedInfo {
                                since: Instant::now(),
                                ip: Some(ip),
                            };
                            *state_arc.write().await = ConnectionState::Connected(info.clone());
                            let _ = events_tx.send(VpnEvent::StateChanged(ConnectionState::Connected(info)));
                            let _ = events_tx.send(VpnEvent::Notify(NotificationKind::Connected));
                        } else {
                            // If there is no parseable output yet, prefer a more accurate
                            // transitional label instead of staying at generic Connecting.
                            let current = state_arc.read().await.clone();
                            if matches!(current, ConnectionState::Connecting) {
                                *state_arc.write().await = ConnectionState::WaitingForBrowserAuth;
                                let _ = events_tx.send(VpnEvent::StateChanged(ConnectionState::WaitingForBrowserAuth));
                            }
                        }
                    }
                }
            }

            // The connect process only exits once the tunnel goes down —
            // user-initiated disconnect, crash, or the network dropping it.
            // Clean up DNS and reflect that in state unless a Failed state
            // was already set above.
            if let Some(mut proc) = process_arc.lock().await.take() {
                let _ = proc.wait().await;
            }
            if restore_dns {
                if let Err(e) = dns.lock().await.restore(None).await {
                    error!("failed to restore DNS after tunnel exit: {e}");
                } else {
                    let _ = events_tx.send(VpnEvent::Notify(NotificationKind::DnsRestored));
                }
            }
            let current = state_arc.read().await.clone();
            if !matches!(current, ConnectionState::Failed(_)) {
                *state_arc.write().await = ConnectionState::Disconnected;
                let _ = events_tx.send(VpnEvent::StateChanged(ConnectionState::Disconnected));
                let _ = events_tx.send(VpnEvent::Notify(NotificationKind::Disconnected));
            }
        });
    }

    pub async fn disconnect(&self) {
        if !self.current_state().await.can_disconnect() {
            warn!("disconnect() called while not connected; ignoring");
            return;
        }

        self.set_state(ConnectionState::Disconnecting).await;

        let (line_tx, mut line_rx) = mpsc::unbounded_channel::<String>();
        let events_tx = self.events_tx.clone();
        tokio::spawn(async move {
            while let Some(line) = line_rx.recv().await {
                let _ = events_tx.send(VpnEvent::LogLine(line));
            }
        });

        if let Err(e) = self.provider.disconnect(line_tx).await {
            error!("gpclient disconnect reported an error: {e}");
            // Fall through anyway: we still force-restore DNS and drop our
            // handle to the connect process below, regardless.
        }

        if let Some(mut proc) = self.process.lock().await.take() {
            let _ = proc.kill().await;
        }

        let restore_dns = self.config.read().await.restore_dns;
        if restore_dns {
            match self.dns.lock().await.restore(None).await {
                Ok(()) => self.emit(VpnEvent::Notify(NotificationKind::DnsRestored)),
                Err(e) => error!("failed to restore DNS after disconnect: {e}"),
            }
        }

        self.set_state(ConnectionState::Disconnected).await;
        self.emit(VpnEvent::Notify(NotificationKind::Disconnected));
    }
}

async fn detect_vpn_ip(iface_ip_re: &Regex) -> Option<String> {
    let output = Command::new("ip")
        .args(["-o", "-4", "addr", "show", "up", "scope", "global"])
        .output()
        .await
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8(output.stdout).ok()?;
    for line in stdout.lines() {
        let caps = match iface_ip_re.captures(line) {
            Some(c) => c,
            None => continue,
        };

        let iface = caps.get(1)?.as_str();
        let ip = caps.get(2)?.as_str();

        let iface_lc = iface.to_ascii_lowercase();
        let looks_like_vpn_iface = iface_lc.starts_with("tun")
            || iface_lc.starts_with("tap")
            || iface_lc.starts_with("ppp")
            || iface_lc.starts_with("wg")
            || iface_lc.starts_with("gp")
            || iface_lc.contains("vpn");

        if looks_like_vpn_iface && is_private_ipv4(ip) {
            return Some(ip.to_string());
        }
    }

    None
}

fn is_private_ipv4(ip: &str) -> bool {
    let mut parts = ip.split('.').filter_map(|p| p.parse::<u8>().ok());
    let (Some(a), Some(b), Some(_c), Some(_d)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };

    a == 10 || (a == 172 && (16..=31).contains(&b)) || (a == 192 && b == 168)
}

fn is_failure_line(line: &str, hard_fail_re: &Regex) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }

    // gpclient may dump XML config keys containing words like "fail"
    // (for example: krb-auth-fail-fallback) that are not actual errors.
    if trimmed.starts_with('<') && trimmed.ends_with('>') {
        return false;
    }

    hard_fail_re.is_match(trimmed)
}
