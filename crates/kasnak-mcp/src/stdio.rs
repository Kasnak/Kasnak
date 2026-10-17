//! stdio transport: newline-delimited JSON-RPC messages on stdin/stdout.
//!
//! Only protocol messages are written to stdout; diagnostics go to stderr.

use crate::EngineAccess;
use crate::protocol::{Core, code, error_response};
use kasnak_core::{Error, Result};
use serde_json::Value;
use std::sync::Arc;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

/// Longest accepted message line (bytes). Longer lines are answered with a parse error.
pub(crate) const MAX_LINE: usize = 64 * 1024 * 1024;

/// Options of [`serve_stdio`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StdioOptions {
    /// Offer the file-system tools (open/save/export by path).
    pub files: bool,
}

/// Serve MCP over stdin/stdout until stdin closes.
///
/// Requests that use the engine (`tools/call`, `resources/read`, batches) run one after the
/// other in arrival order, so pipelined calls see each other's changes; other requests (`ping`,
/// lists, `initialize`) are answered at once, even while a slow tool runs.
pub async fn serve_stdio(access: Arc<dyn EngineAccess>, options: StdioOptions) -> Result<()> {
    serve_io(Arc::new(Core::new(access, options.files)), tokio::io::stdin(), tokio::io::stdout()).await
}

/// True when `msg` must run in arrival order (it reads or changes the document).
fn ordered(msg: &Value) -> bool {
    match msg {
        Value::Array(_) => true,
        m => matches!(m.get("method").and_then(Value::as_str), Some("tools/call" | "resources/read")),
    }
}

/// Serve MCP on any reader/writer pair (newline-delimited JSON).
pub(crate) async fn serve_io<R, W>(core: Arc<Core>, reader: R, writer: W) -> Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
    let writer_task = tokio::spawn(async move {
        let mut writer = writer;
        while let Some(v) = rx.recv().await {
            write_message(&mut writer, &v).await?;
        }
        Ok::<(), std::io::Error>(())
    });
    // Engine requests: one worker, arrival order.
    let (queue, mut queued) = mpsc::unbounded_channel::<Value>();
    let worker = {
        let core = core.clone();
        let tx = tx.clone();
        tokio::spawn(async move {
            while let Some(msg) = queued.recv().await {
                if let Some(reply) = core.handle_value(msg).await {
                    let _ = tx.send(reply);
                }
            }
        })
    };
    let mut reader = BufReader::new(reader);
    let mut line = Vec::new();
    let mut tasks = JoinSet::new();
    let read_result = loop {
        match read_line_limited(&mut reader, &mut line, MAX_LINE).await {
            Err(e) => break Err(Error::from(e)),
            Ok(LineRead::Eof) => break Ok(()),
            Ok(LineRead::TooLong) => {
                let _ =
                    tx.send(error_response(Value::Null, code::PARSE_ERROR, "Parse error: message too long"));
                continue;
            }
            Ok(LineRead::Line) => {}
        }
        let text = line.trim_ascii();
        if text.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_slice(text) {
            Ok(v) => v,
            Err(e) => {
                let _ = tx.send(error_response(Value::Null, code::PARSE_ERROR, format!("Parse error: {e}")));
                continue;
            }
        };
        if ordered(&msg) {
            let _ = queue.send(msg);
            continue;
        }
        let core = core.clone();
        let tx = tx.clone();
        tasks.spawn(async move {
            if let Some(reply) = core.handle_value(msg).await {
                let _ = tx.send(reply);
            }
        });
        while tasks.try_join_next().is_some() {}
    };
    // Finish requests already received, then flush their replies.
    drop(queue);
    let _ = worker.await;
    while tasks.join_next().await.is_some() {}
    drop(tx);
    let written = writer_task.await.map_err(|e| Error::Other(format!("stdio writer failed: {e}")))?;
    read_result?;
    written.map_err(Error::from)
}

/// Write one message as a single line and flush. `serde_json` escapes control characters, so
/// the compact form never contains a raw newline.
pub(crate) async fn write_message<W: AsyncWrite + Unpin>(writer: &mut W, msg: &Value) -> std::io::Result<()> {
    let mut bytes = serde_json::to_vec(msg).map_err(std::io::Error::other)?;
    bytes.push(b'\n');
    writer.write_all(&bytes).await?;
    writer.flush().await
}

/// Result of [`read_line_limited`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineRead {
    /// End of input, nothing read.
    Eof,
    /// A line (without the newline) is in the buffer.
    Line,
    /// The line exceeded the limit and was skipped.
    TooLong,
}

/// Read one `\n`-terminated line into `buf` (cleared first), keeping at most `max` bytes.
pub(crate) async fn read_line_limited<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    max: usize,
) -> std::io::Result<LineRead> {
    buf.clear();
    let mut too_long = false;
    let mut any = false;
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(match (any, too_long) {
                (false, _) => LineRead::Eof,
                (true, true) => LineRead::TooLong,
                (true, false) => LineRead::Line,
            });
        }
        any = true;
        let newline = available.iter().position(|&b| b == b'\n');
        let take = newline.map_or(available.len(), |i| i + 1);
        let chunk = &available[..newline.unwrap_or(available.len())];
        if !too_long {
            if buf.len() + chunk.len() > max {
                too_long = true;
                buf.clear();
            } else {
                buf.extend_from_slice(chunk);
            }
        }
        reader.consume(take);
        if newline.is_some() {
            return Ok(if too_long { LineRead::TooLong } else { LineRead::Line });
        }
    }
}
