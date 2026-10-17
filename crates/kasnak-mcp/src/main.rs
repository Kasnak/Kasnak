//! `kasnak-mcp`: Kasnak's Model Context Protocol server for AI apps.
//!
//! - `kasnak-mcp [--design FILE] [--no-files]` — headless stdio server on its own engine.
//! - `kasnak-mcp --app` — stdio bridge to the running desktop app.
//! - `kasnak-mcp --http PORT [--token T] [--design FILE] [--no-files]` — headless HTTP server.
//! - `kasnak-mcp --print-config` — client configuration snippets.
//!
//! In stdio modes stdout carries only protocol messages; everything else goes to stderr.

use kasnak_engine::Engine;
use kasnak_mcp::{
    HttpOptions, SharedEngine, StdioOptions, bridge_stdio_to_app, client_snippets, generate_token,
    read_connection_file, serve_stdio, start_http,
};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

const HELP: &str = "kasnak-mcp — let AI apps (Claude Desktop, Claude Code, Cursor, …) use Kasnak

USAGE:
  kasnak-mcp [--design FILE] [--no-files]
      Headless MCP server on stdin/stdout with its own design. File tools (open, save,
      export by path) are on unless --no-files. --design opens or imports FILE first.
  kasnak-mcp --app
      Bridge stdin/stdout to the running Kasnak app (turn on MCP in its Settings first).
      Tool calls then change the open document live; each is one undo step.
  kasnak-mcp --http PORT [--token TOKEN] [--design FILE] [--no-files]
      Headless Streamable HTTP server on http://127.0.0.1:PORT/mcp (PORT 0 = any free port).
      Token: --token, else $KASNAK_MCP_TOKEN, else a new random one. Prints {\"url\",\"token\"}.
  kasnak-mcp --print-config
      Print configuration snippets for MCP clients (uses the running app's URL and token).
  kasnak-mcp --help | --version

See docs/mcp.md.";

#[derive(Debug, PartialEq)]
enum Mode {
    Stdio,
    App,
    Http(u16),
    PrintConfig,
    Help,
    Version,
}

#[derive(Debug)]
struct Args {
    mode: Mode,
    design: Option<PathBuf>,
    files: bool,
    token: Option<String>,
}

fn parse_args(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut args = Args { mode: Mode::Stdio, design: None, files: true, token: None };
    let set_mode = |args: &mut Args, m: Mode| {
        if args.mode != Mode::Stdio {
            return Err("choose only one of --app, --http, --print-config".to_string());
        }
        args.mode = m;
        Ok(())
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--app" => set_mode(&mut args, Mode::App)?,
            "--http" => {
                let p = it.next().ok_or("--http needs a port number")?;
                let port = p.parse::<u16>().map_err(|_| format!("invalid port: {p}"))?;
                set_mode(&mut args, Mode::Http(port))?;
            }
            "--print-config" => set_mode(&mut args, Mode::PrintConfig)?,
            "--design" => args.design = Some(PathBuf::from(it.next().ok_or("--design needs a file")?)),
            "--token" => args.token = Some(it.next().ok_or("--token needs a value")?),
            "--no-files" => args.files = false,
            "--files" => args.files = true,
            "-h" | "--help" => return Ok(Args { mode: Mode::Help, ..args }),
            "-V" | "--version" => return Ok(Args { mode: Mode::Version, ..args }),
            other => return Err(format!("unknown argument: {other} (see --help)")),
        }
    }
    if args.mode == Mode::App && (args.design.is_some() || args.token.is_some()) {
        return Err("--app uses the app's document; --design/--token do not apply".into());
    }
    Ok(args)
}

/// Engine with `design` opened (`.kas`) or imported (SVG, machine files).
fn headless_engine(design: Option<&PathBuf>) -> Result<Engine, String> {
    let mut engine = Engine::new();
    if let Some(path) = design {
        let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        engine.import_file(&name, &bytes).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    }
    Ok(engine)
}

fn print_config() -> ExitCode {
    let exe = std::env::current_exe().ok();
    let (url, token, note) = match read_connection_file() {
        Ok(info) => (info.url, info.token, None),
        Err(e) => (
            "http://127.0.0.1:<port>/mcp".to_string(),
            "<token>".to_string(),
            Some(format!(
                "Note: {e}\nThe HTTP snippets below have placeholders; copy them from Kasnak's MCP settings \
                 instead. The stdio (--app) snippets work as they are.\n"
            )),
        ),
    };
    if let Some(n) = note {
        println!("{n}");
    }
    for (client, text) in client_snippets(&url, &token, exe.as_deref()) {
        println!("## {client}\n{text}\n");
    }
    println!("## Headless (no app; its own design, file tools)");
    let exe_text = exe.as_ref().map_or_else(|| "kasnak-mcp".to_string(), |p| p.display().to_string());
    println!("{}", serde_json::json!({"mcpServers": {"kasnak-headless": {"command": exe_text, "args": []}}}));
    ExitCode::SUCCESS
}

async fn run(args: Args) -> Result<(), String> {
    match args.mode {
        Mode::Stdio => {
            let engine = headless_engine(args.design.as_ref())?;
            let access = Arc::new(SharedEngine::new(engine));
            serve_stdio(access, StdioOptions { files: args.files }).await.map_err(|e| e.to_string())
        }
        Mode::App => bridge_stdio_to_app().await.map_err(|e| e.to_string()),
        Mode::Http(port) => {
            let engine = headless_engine(args.design.as_ref())?;
            let token = args
                .token
                .or_else(|| std::env::var("KASNAK_MCP_TOKEN").ok().filter(|t| !t.is_empty()))
                .unwrap_or_else(generate_token);
            let access = Arc::new(SharedEngine::new(engine));
            let server = start_http(access, HttpOptions { port, token: token.clone(), files: args.files })
                .await
                .map_err(|e| e.to_string())?;
            println!("{}", serde_json::json!({"url": server.url(), "token": token}));
            eprintln!("kasnak-mcp: serving {} (Ctrl+C to stop)", server.url());
            let _ = tokio::signal::ctrl_c().await;
            server.shutdown().await;
            Ok(())
        }
        Mode::PrintConfig | Mode::Help | Mode::Version => Ok(()),
    }
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("kasnak-mcp: {e}");
            return ExitCode::from(2);
        }
    };
    match args.mode {
        Mode::Help => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Mode::Version => {
            println!("kasnak-mcp {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Mode::PrintConfig => return print_config(),
        _ => {}
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("kasnak-mcp: cannot start the async runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    let result = runtime.block_on(run(args));
    // Do not wait for a blocked stdin reader thread.
    runtime.shutdown_timeout(Duration::from_millis(500));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("kasnak-mcp: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(a: &[&str]) -> Result<Args, String> {
        parse_args(a.iter().map(|s| s.to_string()))
    }

    #[test]
    fn arguments() {
        let a = parse(&[]).unwrap();
        assert_eq!(a.mode, Mode::Stdio);
        assert!(a.files);
        let a = parse(&["--design", "x.kas", "--no-files"]).unwrap();
        assert_eq!(a.design, Some(PathBuf::from("x.kas")));
        assert!(!a.files);
        assert_eq!(parse(&["--app"]).unwrap().mode, Mode::App);
        assert_eq!(parse(&["--http", "0"]).unwrap().mode, Mode::Http(0));
        assert_eq!(parse(&["--print-config"]).unwrap().mode, Mode::PrintConfig);
        assert!(parse(&["--http"]).is_err());
        assert!(parse(&["--http", "99999"]).is_err());
        assert!(parse(&["--app", "--http", "1"]).is_err());
        assert!(parse(&["--app", "--design", "x"]).is_err());
        assert!(parse(&["--bogus"]).is_err());
    }
}
