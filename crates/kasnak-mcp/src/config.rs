//! Tokens, the desktop app's connection file and ready-to-paste client configurations.

use crate::CONNECTION_FILE_ENV;
use kasnak_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Tauri identifier of the desktop app (its config directory name).
const APP_IDENTIFIER: &str = "org.kasnak.desktop";

/// Name of the connection file inside the app's config directory.
const CONNECTION_FILE_NAME: &str = "mcp.json";

/// A new random access token: 64 lowercase hex characters (256 bits from the OS RNG).
pub fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    if getrandom::fill(&mut bytes).is_err() {
        fallback_random(&mut bytes);
    }
    let mut s = String::with_capacity(64);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// Randomness without `getrandom` (practically never used): std's randomly keyed SipHash.
fn fallback_random(bytes: &mut [u8]) {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let nanos =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    for (i, chunk) in bytes.chunks_mut(8).enumerate() {
        let mut h = RandomState::new().build_hasher();
        h.write_usize(i);
        h.write_u128(nanos);
        h.write_u32(std::process::id());
        let v = h.finish().to_le_bytes();
        chunk.copy_from_slice(&v[..chunk.len()]);
    }
}

/// Contents of the connection file the desktop app writes while its MCP server runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionInfo {
    /// Endpoint, e.g. `http://127.0.0.1:47123/mcp`.
    pub url: String,
    /// Bearer token.
    pub token: String,
    /// Process id of the app (diagnostics).
    pub pid: u32,
}

/// Connection file the desktop app writes while its MCP server runs: `{"url","token","pid"}`
/// at `<config dir>/org.kasnak.desktop/mcp.json` (Windows `%APPDATA%`, macOS
/// `~/Library/Application Support`, Linux `$XDG_CONFIG_HOME` or `~/.config`). The environment
/// variable [`CONNECTION_FILE_ENV`] overrides the path. `None` when no config directory exists.
pub fn connection_file() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(CONNECTION_FILE_ENV).filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    dirs::config_dir().map(|d| d.join(APP_IDENTIFIER).join(CONNECTION_FILE_NAME))
}

/// Write the connection file (atomically; owner-only permissions on Unix). Returns its path.
pub fn write_connection_file(info: &ConnectionInfo) -> Result<PathBuf> {
    let path = connection_file().ok_or_else(|| Error::Io("no configuration directory".into()))?;
    write_connection_file_to(&path, info)?;
    Ok(path)
}

/// Read the connection file, with messages written for the user.
pub fn read_connection_file() -> Result<ConnectionInfo> {
    let path = connection_file().ok_or_else(|| Error::Io("no configuration directory".into()))?;
    read_connection_file_from(&path)
}

/// Remove the connection file (the app's MCP server stopped). Missing files are fine.
pub fn remove_connection_file() -> Result<()> {
    match connection_file() {
        Some(path) => match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        },
        None => Ok(()),
    }
}

pub(crate) fn write_connection_file_to(path: &Path, info: &ConnectionInfo) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(info)?;
    let tmp = path.with_extension("json.tmp");
    write_private(&tmp, text.as_bytes())?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(())
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    f.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // Windows: the per-user profile directory is already private to the user.
    std::fs::write(path, bytes)
}

pub(crate) fn read_connection_file_from(path: &Path) -> Result<ConnectionInfo> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::Io(format!(
                "Kasnak is not running, or \"Let AI apps use Kasnak\" (MCP) is off in its Settings \
                 (no connection file at {})",
                path.display()
            ))
        } else {
            Error::Io(format!("cannot read {}: {e}", path.display()))
        }
    })?;
    serde_json::from_str(&text)
        .map_err(|e| Error::Parse(format!("invalid connection file {}: {e}", path.display())))
}

/// Quote a command-line argument for the user's shell when needed.
fn shell_quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:\\=@+,".contains(c)) {
        s.to_string()
    } else {
        format!("\"{}\"", s.replace('"', "\\\""))
    }
}

/// Ready-to-paste configurations for MCP clients: `(client, text)` pairs.
///
/// `url`/`token` are the running HTTP server's; `bridge_exe` is the `kasnak-mcp` executable
/// (stdio bridge `--app`); without it the snippets assume `kasnak-mcp` is on `PATH`.
pub fn client_snippets(url: &str, token: &str, bridge_exe: Option<&Path>) -> Vec<(String, String)> {
    let exe = bridge_exe.map_or_else(|| "kasnak-mcp".to_string(), |p| p.display().to_string());
    let auth = format!("Bearer {token}");
    let pretty = |v: serde_json::Value| serde_json::to_string_pretty(&v).unwrap_or_default();
    vec![
        (
            "Claude Desktop".to_string(),
            pretty(json!({"mcpServers": {"kasnak": {"command": exe, "args": ["--app"]}}})),
        ),
        (
            "Claude Code".to_string(),
            format!(
                "claude mcp add --transport http kasnak {} --header {}",
                shell_quote(url),
                shell_quote(&format!("Authorization: {auth}"))
            ),
        ),
        ("Claude Code (stdio)".to_string(), format!("claude mcp add kasnak -- {} --app", shell_quote(&exe))),
        (
            "Cursor".to_string(),
            pretty(json!({"mcpServers": {"kasnak": {"url": url, "headers": {"Authorization": auth}}}})),
        ),
        (
            "VS Code".to_string(),
            pretty(
                json!({"servers": {"kasnak": {"type": "http", "url": url, "headers": {"Authorization": auth}}}}),
            ),
        ),
        (
            "Other (Streamable HTTP)".to_string(),
            format!("URL: {url}\nHeader: Authorization: {auth}\nTransport: Streamable HTTP"),
        ),
        ("Other (stdio)".to_string(), format!("Command: {} --app", shell_quote(&exe))),
    ]
}
