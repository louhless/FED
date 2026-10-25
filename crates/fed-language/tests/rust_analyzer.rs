//! Opt-in integration check against an installed, real rust-analyzer process.
use anyhow::{Context, Result};
use fed_language::lsp::{self, Client, Event};
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

fn response(client: &Client, request_id: u64, deadline: Instant) -> Result<Value> {
    loop {
        let event = client
            .events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .context("Timed out waiting for rust-analyzer response")?;
        match event {
            Event::Response {
                request_id: id,
                result,
                ..
            } if id == request_id => return Ok(result),
            Event::Error(error) => anyhow::bail!(error),
            _ => {}
        }
    }
}

#[test]
#[ignore = "Requires rust-analyzer on PATH; run with --ignored"]
fn rust_analyzer_end_to_end() -> Result<()> {
    let dir = tempfile::tempdir()?;
    std::fs::create_dir(dir.path().join("src"))?;
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname=\"fed_lsp_check\"\nversion=\"0.1.0\"\nedition=\"2024\"\n",
    )?;
    let text = "fn answer() -> u32 { 42 }\nfn main() { let n = answer(); }\nfn broken( {\n";
    let path = dir.path().canonicalize()?.join("src/main.rs");
    std::fs::write(&path, text)?;
    let uri = lsp::file_uri(&path)?;
    let client = Client::start(dir.path(), Arc::new(|| {}))?;
    let deadline = Instant::now() + Duration::from_secs(60);
    client.open(&uri, text, 1);
    let mut connected = false;
    let mut diagnostics = false;
    while !connected || !diagnostics {
        let event = client
            .events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))?;
        eprintln!("LSP event: {event:?}");
        match event {
            Event::Status(status) if status.contains("connected") => connected = true,
            Event::Diagnostics(params)
                if params["diagnostics"]
                    .as_array()
                    .is_some_and(|a| !a.is_empty()) =>
            {
                diagnostics = true
            }
            Event::Error(error) => anyhow::bail!(error),
            _ => {}
        }
    }
    let params = json!({"textDocument":{"uri":uri},"position":{"line":1,"character":24}});
    let request = client.request("textDocument/hover", params.clone());
    assert!(
        !response(&client, request, deadline)?.is_null(),
        "Expected hover information for answer"
    );
    let request = client.request("textDocument/definition", params);
    let definition = response(&client, request, deadline)?;
    assert!(
        definition.as_array().is_some_and(|a| !a.is_empty())
            || definition["uri"].is_string()
            || definition["targetUri"].is_string(),
        "Expected a concrete definition location"
    );
    let request = client.request(
        "textDocument/completion",
        json!({"textDocument":{"uri":uri},"position":{"line":1,"character":23}}),
    );
    let completions = response(&client, request, deadline)?;
    assert!(
        completions
            .as_array()
            .or_else(|| completions["items"].as_array())
            .is_some_and(|a| !a.is_empty()),
        "Expected completion items"
    );
    let corrected = "fn answer() -> u32 { 42 }\nfn main() { let _n = answer(); }\n";
    client.change(&uri, corrected, 2);
    loop {
        match client
            .events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))?
        {
            Event::Diagnostics(params)
                if params["version"] == 2
                    && params["diagnostics"]
                        .as_array()
                        .is_some_and(|a| a.iter().all(|d| d["code"] != "syntax-error")) =>
            {
                break;
            }
            Event::Error(error) => anyhow::bail!(error),
            _ => {}
        }
    }
    client.close(&uri);
    // Dropping Client sends shutdown/exit and terminates an unresponsive child after a timeout.
    client.shutdown()?;
    Ok(())
}
