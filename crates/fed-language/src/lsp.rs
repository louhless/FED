//! Minimal stdio LSP transport. A Tokio runtime owns each server on a dedicated thread.
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    process::Command,
    sync::mpsc as async_mpsc,
};

#[derive(Debug)]
pub enum Event {
    Status(String),
    Diagnostics(Value),
    Response {
        request_id: u64,
        method: String,
        result: Value,
    },
    Error(String),
}

enum CommandMessage {
    Notify(&'static str, Value),
    Request(u64, &'static str, Value),
    Shutdown,
}

pub struct Client {
    commands: async_mpsc::UnboundedSender<CommandMessage>,
    pub events: mpsc::Receiver<Event>,
    next_request: AtomicU64,
    worker: Option<std::thread::JoinHandle<()>>,
}

pub fn file_uri(path: &Path) -> Result<String> {
    let uri = url::Url::from_file_path(path)
        .map(String::from)
        .map_err(|_| anyhow::anyhow!("Path must be absolute"))?;
    // rust-analyzer normalizes Windows drive letters in document URIs.
    #[cfg(windows)]
    let uri = {
        let mut uri = uri;
        if uri.starts_with("file:///") && uri.as_bytes().get(9) == Some(&b':') {
            let letter = uri[8..9].to_ascii_lowercase();
            uri.replace_range(8..9, &letter);
        }
        uri
    };
    Ok(uri)
}

pub fn uri_path(uri: &str) -> Result<std::path::PathBuf> {
    let path = url::Url::parse(uri)?
        .to_file_path()
        .map_err(|_| anyhow::anyhow!("Definition is not a local file"))?;
    Ok(path.canonicalize().unwrap_or(path))
}

/// The protocol uses UTF-16 code units, while the editor uses Unicode scalar indices.
pub fn position(text: &ropey::Rope, index: usize) -> Value {
    let index = index.min(text.len_chars());
    let line = text.char_to_line(index);
    let character: usize = text
        .slice(text.line_to_char(line)..index)
        .chars()
        .map(char::len_utf16)
        .sum();
    json!({"line":line,"character":character})
}

pub fn char_index(text: &ropey::Rope, line: usize, column_utf16: usize) -> usize {
    let line = line.min(text.len_lines() - 1);
    let mut units = 0;
    let chars = text
        .line(line)
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= column_utf16 && !matches!(c, '\r' | '\n')
        })
        .count();
    text.line_to_char(line) + chars
}

impl Client {
    pub fn start(root: &Path, wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self> {
        let uri = file_uri(root)?;
        let cwd = root.to_owned();
        let (tx, rx) = async_mpsc::unbounded_channel();
        let (events, event_rx) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("fed-rust-analyzer".into())
            .spawn(move || {
                let emit = |event| {
                    let _ = events.send(event);
                    wake();
                };
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(anyhow::Error::from)
                    .and_then(|runtime| runtime.block_on(run(&cwd, &uri, rx, &emit)));
                if let Err(error) = result {
                    emit(Event::Error(format!("rust-analyzer: {error:#}")));
                }
                emit(Event::Status("Stopped".into()));
            })?;
        Ok(Self {
            commands: tx,
            events: event_rx,
            next_request: AtomicU64::new(1),
            worker: Some(worker),
        })
    }
    /// Gracefully stop and join the server thread. Use outside the UI thread.
    pub fn shutdown(mut self) -> Result<()> {
        let _ = self.commands.send(CommandMessage::Shutdown);
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| anyhow::anyhow!("Language server worker panicked"))?;
        }
        Ok(())
    }
    pub fn notify(&self, method: &'static str, params: Value) {
        let _ = self.commands.send(CommandMessage::Notify(method, params));
    }
    pub fn request(&self, method: &'static str, params: Value) -> u64 {
        let id = self.next_request.fetch_add(1, Ordering::Relaxed);
        let _ = self
            .commands
            .send(CommandMessage::Request(id, method, params));
        id
    }
    pub fn open(&self, uri: &str, text: &str, version: i64) {
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument":{"uri":uri,"languageId":"rust","version":version,"text":text}}),
        );
    }
    pub fn change(&self, uri: &str, text: &str, version: i64) {
        self.notify(
            "textDocument/didChange",
            json!({"textDocument":{"uri":uri,"version":version},"contentChanges":[{"text":text}]}),
        );
    }
    pub fn close(&self, uri: &str) {
        self.notify("textDocument/didClose", json!({"textDocument":{"uri":uri}}));
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.commands.send(CommandMessage::Shutdown);
    }
}

async fn write_frame(writer: &mut (impl AsyncWrite + Unpin), value: &Value) -> Result<()> {
    let body = serde_json::to_vec(value)?;
    writer
        .write_all(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes())
        .await?;
    writer.write_all(&body).await?;
    writer.flush().await?;
    Ok(())
}

async fn read_frame(reader: &mut (impl AsyncBufRead + Unpin)) -> Result<Value> {
    let mut length = None;
    let mut total = 0;
    loop {
        let mut line = String::new();
        if (&mut *reader)
            .take((8193 - total) as u64)
            .read_line(&mut line)
            .await?
            == 0
        {
            bail!("Server closed its output");
        }
        total += line.len();
        if total > 8192 {
            bail!("Oversized JSON-RPC header");
        }
        if line.trim().is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':')
            && key.eq_ignore_ascii_case("Content-Length")
        {
            length = Some(value.trim().parse::<usize>()?);
        }
    }
    let length = length.context("Missing Content-Length")?;
    if length > 16 * 1024 * 1024 {
        bail!("Oversized JSON-RPC message");
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

async fn run(
    root: &Path,
    uri: &str,
    mut commands: async_mpsc::UnboundedReceiver<CommandMessage>,
    emit: &impl Fn(Event),
) -> Result<()> {
    use std::process::Stdio;
    let mut command = Command::new("rust-analyzer");
    command
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let mut child = command.spawn().context(
        "Cannot start rust-analyzer. Install it and add it to PATH, then restart language services",
    )?;
    let mut writer = child
        .stdin
        .take()
        .context("Missing language server stdin")?;
    let stdout = child
        .stdout
        .take()
        .context("Missing language server stdout")?;
    let stderr = child
        .stderr
        .take()
        .context("Missing language server stderr")?;
    // A dedicated frame reader is essential: cancelling a partial read in select! corrupts framing.
    let (frames_tx, mut frames) = async_mpsc::channel(128);
    let reader = tokio::spawn(async move {
        let mut reader = BufReader::new(stdout);
        loop {
            let frame = read_frame(&mut reader).await;
            let failed = frame.is_err();
            if frames_tx.send(frame).await.is_err() || failed {
                break;
            }
        }
    });
    let stderr_task = tokio::spawn(async move {
        let mut stderr = stderr;
        let mut bytes = [0; 4096];
        while let Ok(n) = stderr.read(&mut bytes).await {
            if n == 0 {
                break;
            }
        }
    });
    emit(Event::Status("Starting rust-analyzer…".into()));
    write_frame(&mut writer, &json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
        "processId":std::process::id(),"clientInfo":{"name":"FED","version":env!("CARGO_PKG_VERSION")},
        "rootUri":uri,"workspaceFolders":[{"uri":uri,"name":"workspace"}],
        "capabilities":{"general":{"positionEncodings":["utf-16"]},"textDocument":{"synchronization":{"didSave":true},"publishDiagnostics":{"versionSupport":true},
            "completion":{"completionItem":{"snippetSupport":false}},"hover":{"contentFormat":["plaintext"]}}}
    }})).await?;
    let mut ready = false;
    let mut next_id = 1u64;
    let mut pending: HashMap<u64, (String, u64)> = HashMap::new();
    let mut queued = VecDeque::new();
    let mut shutdown_id = None;
    let startup_deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut shutdown_deadline = None;
    let result = loop {
        let deadline = shutdown_deadline.unwrap_or(if ready {
            tokio::time::Instant::now() + std::time::Duration::from_secs(86400)
        } else {
            startup_deadline
        });
        tokio::select! {
            _ = tokio::time::sleep_until(deadline) => {
                if shutdown_deadline.is_some() { break Ok(()); }
                if !ready { break Err(anyhow::anyhow!("Initialization timed out")); }
            },
            frame = frames.recv() => {
                let frame = match frame { Some(Ok(frame)) => frame, Some(Err(error)) => break Err(error), None => break Ok(()) };
                if let Some(method) = frame.get("method").and_then(Value::as_str) {
                    if let Some(id) = frame.get("id") {
                        let response = if method == "workspace/configuration" {
                            json!({"jsonrpc":"2.0","id":id,"result":frame["params"]["items"].as_array().map(|items| vec![Value::Null;items.len()]).unwrap_or_default()})
                        } else if method == "client/registerCapability" || method == "window/workDoneProgress/create" {
                            json!({"jsonrpc":"2.0","id":id,"result":null})
                        } else { json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unsupported client request"}}) };
                        write_frame(&mut writer,&response).await?;
                    } else if method == "textDocument/publishDiagnostics" { emit(Event::Diagnostics(frame["params"].clone())); }
                    else if (method == "window/showMessage" || method == "window/logMessage")
                        && let Some(message)=frame["params"]["message"].as_str() {emit(Event::Status(message.into()));}
                } else if let Some(id) = frame["id"].as_u64() {
                    if Some(id) == shutdown_id {
                        write_frame(&mut writer,&json!({"jsonrpc":"2.0","method":"exit","params":null})).await?;
                        let _ = tokio::time::timeout(std::time::Duration::from_secs(2),child.wait()).await;
                        break Ok(());
                    }
                    if id == 0 {
                        if !frame["error"].is_null() { break Err(anyhow::anyhow!("Initialization failed: {}", frame["error"])); }
                        write_frame(&mut writer,&json!({"jsonrpc":"2.0","method":"initialized","params":{}})).await?;
                        ready = true;
                        emit(Event::Status("rust-analyzer connected".into()));
                        while let Some((method,params)) = queued.pop_front() {
                            write_frame(&mut writer,&json!({"jsonrpc":"2.0","method":method,"params":params})).await?;
                        }
                    } else if let Some((method,request_id)) = pending.remove(&id) {
                        if !frame["error"].is_null() { emit(Event::Error(frame["error"].to_string())); }
                        else { emit(Event::Response { request_id, method, result: frame["result"].clone() }); }
                    }
                }
            },
            command = commands.recv(), if shutdown_deadline.is_none() => {
                match command {
                    Some(CommandMessage::Notify(method,params)) => {
                        if ready { write_frame(&mut writer,&json!({"jsonrpc":"2.0","method":method,"params":params})).await?; }
                        else { queued.push_back((method,params)); }
                    },
                    Some(CommandMessage::Request(request_id,method,params)) if ready => {
                        pending.insert(next_id,(method.into(),request_id));
                        write_frame(&mut writer,&json!({"jsonrpc":"2.0","id":next_id,"method":method,"params":params})).await?;
                        next_id += 1;
                    },
                    Some(CommandMessage::Request(_,_, _)) => emit(Event::Status("Language server is still initializing".into())),
                    Some(CommandMessage::Shutdown) | None => {
                        if !ready { break Ok(()); }
                        shutdown_id = Some(next_id);
                        write_frame(&mut writer,&json!({"jsonrpc":"2.0","id":next_id,"method":"shutdown","params":null})).await?;
                        shutdown_deadline = Some(tokio::time::Instant::now()+std::time::Duration::from_secs(2));
                        commands.close();
                    }
                }
            }
        }
    };
    reader.abort();
    stderr_task.abort();
    let _ = child.kill().await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn framing_handles_fragmented_and_adjacent_messages() -> Result<()> {
        let (mut writer, reader) = tokio::io::duplex(2048);
        let one = json!({"id":1,"result":"é🌍"});
        write_frame(&mut writer, &one).await?;
        write_frame(&mut writer, &json!({"id":2})).await?;
        let mut reader = BufReader::new(reader);
        assert_eq!(read_frame(&mut reader).await?, one);
        assert_eq!(read_frame(&mut reader).await?["id"], 2);
        Ok(())
    }
    #[test]
    fn utf16_positions_and_file_uris() -> Result<()> {
        let text = ropey::Rope::from_str("é🌍x\r\nsecond");
        assert_eq!(position(&text, 2), json!({"line":0,"character":3}));
        assert_eq!(char_index(&text, 0, 3), 2);
        assert_eq!(char_index(&text, 1, 2), 7);
        let path = std::env::current_dir()?.join("with spaces.rs");
        assert_eq!(file_uri(&uri_path(&file_uri(&path)?)?)?, file_uri(&path)?);
        Ok(())
    }
}
