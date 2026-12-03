//! Explicit opt-in Machine Fabric toolset on the existing RigInfinity RAP
//! proxy. AMF owns policy, operations and receipts; no second machine daemon.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::BoxError;
use crate::mcp_proxy::{McpClient, start_client_proxy};

pub const COMMAND_ENV: &str = "ASPACE_DC_MCP_COMMAND_JSON";
pub const MANIFEST_NAME: &str = "sovereign-dc-rap.json";
const REQUIRED_TOOLS: [&str; 6] = [
    "amf_presence",
    "amf_health",
    "amf_capabilities",
    "amf_execute",
    "amf_get_receipt",
    "amf_usage",
];

/// Owns the proxy for this daemon lifetime. No mutation is attempted at startup.
pub struct SovereignDcProxy {
    task: tokio::task::JoinHandle<()>,
    manifest: PathBuf,
}

impl Drop for SovereignDcProxy {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_file(&self.manifest);
    }
}

fn parse_command(raw: &str) -> Result<Vec<String>, BoxError> {
    let command: Vec<String> = serde_json::from_str(raw)?;
    if command.is_empty() || command.iter().any(|s| s.trim().is_empty()) {
        return Err("AMF MCP command must contain nonempty argv".into());
    }
    Ok(command)
}

pub async fn start_if_configured(dir: &Path) -> Result<Option<SovereignDcProxy>, BoxError> {
    let manifest = dir.join(MANIFEST_NAME);
    // Discovery belongs to this daemon state directory. Never leave a
    // stale ONLINE endpoint on a failed reinitialization.
    match std::fs::remove_file(&manifest) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let raw = match std::env::var(COMMAND_ENV) {
        Ok(raw) => raw,
        Err(std::env::VarError::NotPresent) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let command = parse_command(&raw)?;
    let client = McpClient::stdio("aspace_sovereign_dc", command, HashMap::new());
    let tools = tokio::time::timeout(Duration::from_secs(45), client.list_tools()).await??;
    if REQUIRED_TOOLS
        .iter()
        .any(|name| !tools.iter().any(|tool| tool.name == *name))
    {
        return Err("AMF MCP toolset incomplete".into());
    }
    let health = tokio::time::timeout(
        Duration::from_secs(30),
        client.invoke_tool("amf_health", serde_json::json!({})),
    )
    .await??;
    let health: serde_json::Value = serde_json::from_str(&health)?;
    if health.get("aggregate").and_then(serde_json::Value::as_str) != Some("ONLINE") {
        return Err("AMF MCP health is not ONLINE".into());
    }
    let (port, task) = start_client_proxy(client).await?;
    let proxy = SovereignDcProxy { task, manifest };
    let tmp = dir.join("sovereign-dc-rap.json.tmp");
    let record = serde_json::json!({
        "schema": "aspace.riginfinity.sovereign-dc.v1",
        "manifest_url": format!("http://127.0.0.1:{port}/.well-known/rap-toolset"),
        "endpoint": format!("http://127.0.0.1:{port}"),
        "daemon_pid": std::process::id(),
        "authority": "machine-fabric",
        "operations": ["aspace_sovereign_dc_list_tools", "aspace_sovereign_dc_invoke_tool"]
    });
    std::fs::write(&tmp, serde_json::to_vec_pretty(&record)?)?;
    std::fs::rename(&tmp, &proxy.manifest)?;
    Ok(Some(proxy))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_argv_contract() {
        assert_eq!(parse_command(r#"["python","bridge.py"]"#).unwrap().len(), 2);
        assert!(parse_command("[]").is_err());
        assert!(parse_command(r#"[""]"#).is_err());
        assert!(parse_command(r#""python bridge.py""#).is_err());
    }
}
