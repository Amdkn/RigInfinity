//! RigInfinity Deterministic Rust Daemon Core (A'Space OS V5)
//! Merges hydro-project/infinity RAP session engine with OpenRig 578-Holon Quality Control.
//!
//! D-N051 F8 pas 3 — the daemon is no longer a stub: the four
//! functions of the upstream `infinity-daemon` (gel `e1a3e4b`) are
//! ported here as native modules (session manager, RAP callback,
//! MCP proxy, memory/session stores). Providers (bedrock, rig) and
//! the slack-bot are NOT ported (D3 OUT); the WebSocket + web-asset
//! UI is NOT ported either (UI surface — local clients use the Unix
//! socket, remote tools use RAP). The daemon is local-first: every
//! listener binds 127.0.0.1 only (D6), never 0.0.0.0.
//!
//! D-N051 F8 pas 4 — the OpenRig daemon is retired: its three functions
//! live here as native modules (`openrig_state` for the SQLite state,
//! `openrig_context_packs` for the context packs, `openrig_terminal`
//! for the Herdr socket transport, `openrig_lineage` for the ULID
//! lineage scheduler that replaces the bind's `Date.now()` spawner).
//! The Hono HTTP server is NOT ported — its routes are re-implemented
//! here, in Rust, not copied.
//!
//! D-N051 F8 pas 5 — the agent-zero engine is native: its four
//! functions live here as native modules (`agent` for the Agent loop,
//! `provider` for the gateway-only model client, `memory` for the
//! unified Shared Brain memory, `job` for the scheduler-as-job-loop).
//! LiteLLM and provider keys are NOT ported (D9); the cron is NOT
//! ported (D7); the WebUI server is NOT ported — it stays a surface,
//! re-pointed at the single daemon (D3). The pas-4 functions (state
//! SQLite, context-packs, Herdr terminal) are a NAMED DEPENDENCY
//! (§D8): this pas ports against the pas-3 base, it does not await
//! them — they are present in this tree from pas 4.
//!
//! D-N052 R2 (= F8 pas 6) — the prime-agent recursion engine is
//! native: its four functions live here as native modules
//! (`prime_agent_rlm` for spawn/collect/end_turn with bounded
//! recursion, `prime_agent_refine` for the Continual Harness with
//! its durable JSON store, `prime_agent_runtime` for the Python REPL
//! as a re-pointed surface, `prime_agent_daemon` for `pa-daemon` as
//! a reference that is never launched). The fork's default-ON
//! analytics endpoint is NOT ported (H-M4); no provider key is read
//! (D9); no second daemon is ever launched (H-F8-1, H-F8-2).
//! Merged into `aspace-v5-native` at F8 pas 8 (D-N051): `/refine` is
//! available — `refine_available()` proves it by planning and
//! applying a real refinement on an in-memory harness state (R-J10).
//!
//! D-N054 SC-1 — the native source control read API lives here as the
//! `source_control` module: the 6-query contract of D4 (diff, blame,
//! ancestor live at SC-1, served above the GitHub API without a clone;
//! receipt, judgment, holdout structured-pending until SC-3/SC-4/SC-5).
//! No code is copied from `CarterT27/scion` (reference only, clean-room).
//!
//! D-N054 SC-2 — the changeset WAL lives here as the `changeset`
//! module: one append-only entry per changeset, content-addressed
//! pointers (SHA-256), the factory SQLite store extended — not
//! duplicated — with WAL mode on. No code is copied from
//! `CarterT27/scion` (reference only, clean-room).
//!
//! D-N051 F8 pas 7 — the coworkers surface is native: its five
//! functions live here as the `bots` module (platform + 3 skins,
//! computer-service `:4100` with the `x-openbot-bot-id` header kept
//! verbatim, routines as job-loop entries with proof by receipt,
//! coworker threads in the Shared Brain without Intelligence).
//! The 16 `agent-*` shims, Spire, Postgres, `cron-parser` and the
//! OpenDuet 0.2.0 vendu are NOT ported (D14, D5, D2). The pas 6
//! functions (RLM, `/refine`) were a NAMED DEPENDENCY (§D9), merged
//! at F8 pas 8 — `/refine` is available, proved by behaviour (R-J10).

pub mod agent;
pub mod bots;
pub mod changeset;
pub mod client;
pub mod http;
pub mod job;
pub mod mcp_proxy;
pub mod memory;
pub mod memory_store;
pub mod openrig_context_packs;
pub mod openrig_lineage;
pub mod openrig_state;
pub mod openrig_terminal;
pub mod prime_agent_daemon;
pub mod prime_agent_refine;
pub mod prime_agent_rlm;
pub mod prime_agent_runtime;
pub mod provider;
pub mod rap;
pub mod rap_callback;
pub mod rap_servers;
pub mod session;
pub mod session_store;
pub mod source_control;
pub mod sovereign_dc;

use std::path::PathBuf;

use tokio::net::UnixListener;

use crate::rap_callback::{RapCallbackBridge, serve_callbacks};
use crate::session::{SessionManager, SharedSessionManager};

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HolonExecutionState {
    Dormant,
    ClaimedExclusive {
        borrower_holon: String,
        fencing_token: u64,
    },
    ExecutingGoldfish {
        worktree: String,
    },
    VerifyingOutsideJudge,
    HaltedByBeth,
}

#[derive(Debug, Clone)]
pub struct RigInfinitySession {
    pub root_thread_id: String,
    pub area_code: String,
    pub fractal_layer: String,
    pub state: HolonExecutionState,
}

/// Population cap, carried as a constant (D8). **Not measured, not
/// guaranteed**: the scheduler cap from the bind / README claim.
pub const INFINITY_POPULATION_CAP: u32 = 75_000;
/// Fractal layer the plugin declares authoritative (4L, D2).
pub const FRACTAL_LAYER: &str = "4L";

/// Line printed to stdout when `run_daemon` is called with
/// `announce_ready = true`, once initialization has succeeded and the daemon
/// is serving. It must remain the daemon's only stdout output.
pub const DAEMON_READY_LINE: &str = "infinity-daemon ready";

/// State directory: `$INFINITY_STATE_DIR`, else `~/.infinity`.
pub fn state_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("INFINITY_STATE_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_owned());
    PathBuf::from(home).join(".infinity")
}

fn socket_path() -> PathBuf {
    state_dir().join("daemon.sock")
}

/// Loopback guard (D6): refuse any bind host that is not loopback.
fn require_loopback(host: &str) -> Result<(), BoxError> {
    let host = host.trim().trim_matches(['[', ']']);
    let ok = host == "localhost"
        || host == "::1"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    if ok {
        Ok(())
    } else {
        Err(format!("refused non-loopback bind {host:?}: the daemon is localhost-only (D6)").into())
    }
}

/// Launch a fully-initialized session manager: bind the RAP callback
/// listener, build the [`SessionManager`] with the listener's callback
/// URL, and start serving callbacks into it. This is the shared startup
/// path for the daemon and direct (daemonless) mode.
pub async fn launch_session_manager(state_dir: PathBuf) -> Result<SharedSessionManager, BoxError> {
    let bridge = RapCallbackBridge::bind().await?;
    let session_manager = SessionManager::new(state_dir, bridge.callback_url().to_owned()).await?;
    Ok(serve_callbacks(bridge, session_manager))
}

/// Run the daemon until it receives a shutdown signal. When
/// `announce_ready` is true, prints [`DAEMON_READY_LINE`] to stdout
/// after all initialization has succeeded.
pub async fn run_daemon(announce_ready: bool) -> Result<(), BoxError> {
    let dir = state_dir();
    std::fs::create_dir_all(&dir)?;

    // The WS bind is honoured as a loopback-only policy even though the
    // WS server itself is not ported (UI surface): a non-loopback
    // `INFINITY_WS_BIND` is refused rather than silently ignored.
    let ws_bind_addr = std::env::var("INFINITY_WS_BIND").unwrap_or_else(|_| "127.0.0.1".to_owned());
    require_loopback(&ws_bind_addr)?;

    let sock_path = socket_path();
    if sock_path.exists() {
        std::fs::remove_file(&sock_path)?;
    }
    let listener = UnixListener::bind(&sock_path)?;
    tracing::info!("daemon listening on {}", sock_path.display());

    let session_manager = launch_session_manager(dir.clone()).await?;
    let _sovereign_dc = sovereign_dc::start_if_configured(&dir).await?;
    tracing::info!("shared callback server started");

    if announce_ready {
        println!("{DAEMON_READY_LINE}");
    }

    let shutdown = async {
        let mut sigint = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())
            .expect("failed to register SIGINT handler");
        let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to register SIGTERM handler");
        tokio::select! {
            _ = sigint.recv() => {}
            _ = sigterm.recv() => {}
        }
        tracing::info!("received shutdown signal");
    };

    tokio::select! {
        _ = async {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        let mgr = session_manager.clone();
                        tokio::task::spawn(async move {
                            client::handle_client(stream, mgr).await;
                        });
                    }
                    Err(e) => {
                        tracing::warn!("accept error: {e}");
                    }
                }
            }
        } => {}
        _ = shutdown => {}
    }

    let _ = std::fs::remove_file(&sock_path);

    // Stop every booted RAP server; sessions themselves need no teardown
    // (their state is already durable, and they resume on the next input
    // after the daemon restarts).
    {
        let mgr = session_manager.lock().await;
        mgr.shutdown_all_rap().await;
    }

    tracing::info!("daemon shut down");
    Ok(())
}
