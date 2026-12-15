//! IDE Language Server Protocol (LSP) server implementing JSON-RPC 2.0 over stdio:
//! - Live `textDocument/publishDiagnostics` on open/change/save
//! - `textDocument/codeAction` Quick Fixes backed by `crate::fixer`

use crate::config::ConfigFile;
use crate::engine;
use crate::fixer;
use crate::model::{Issue, Language, Severity};
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

struct DocState {
    path: PathBuf,
    language: Option<Language>,
    text: String,
    issues: Vec<Issue>,
}

/// Runs the EcoScan LSP server over standard input/output.
pub fn run_lsp_stdio() -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let reader = BufReader::new(stdin.lock());
    let writer = BufWriter::new(stdout.lock());
    run_lsp_loop(reader, writer)
}

/// Generic framed JSON-RPC loop (testable offline via in-memory readers/writers).
pub fn run_lsp_loop<R: BufRead, W: Write>(mut reader: R, mut writer: W) -> Result<()> {
    let mut docs: HashMap<String, DocState> = HashMap::new();
    let mut shutdown_requested = false;

    while let Some(msg) = read_lsp_message(&mut reader)? {
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);

        match method {
            "initialize" => {
                if let Some(req_id) = id {
                    let result = json!({
                        "capabilities": {
                            "textDocumentSync": 1,
                            "codeActionProvider": {
                                "codeActionKinds": ["quickfix", "source.fixAll.ecoscan"]
                            }
                        },
                        "serverInfo": {
                            "name": "ecoscan-lsp",
                            "version": env!("CARGO_PKG_VERSION")
                        }
                    });
                    write_lsp_response(&mut writer, req_id, result)?;
                }
            }
            "shutdown" => {
                shutdown_requested = true;
                if let Some(req_id) = id {
                    write_lsp_response(&mut writer, req_id, Value::Null)?;
                }
            }
            "exit" => {
                let _ = shutdown_requested;
                break;
            }
            "textDocument/didOpen" => {
                if let Some(td) = params.get("textDocument") {
                    if let (Some(uri), Some(text)) = (
                        td.get("uri").and_then(|v| v.as_str()),
                        td.get("text").and_then(|v| v.as_str()),
                    ) {
                        let path = uri_to_path(uri);
                        let language = Language::from_path(&path);
                        let issues = analyze_doc(&path, language, text);
                        publish_diagnostics(&mut writer, uri, &issues)?;
                        docs.insert(
                            uri.to_string(),
                            DocState {
                                path,
                                language,
                                text: text.to_string(),
                                issues,
                            },
                        );
                    }
                }
            }
            "textDocument/didChange" => {
                let uri = params
                    .pointer("/textDocument/uri")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                let new_text = params
                    .pointer("/contentChanges/0/text")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let (Some(uri), Some(text)) = (uri, new_text) {
                    if let Some(state) = docs.get_mut(&uri) {
                        state.text = text;
                        state.issues = analyze_doc(&state.path, state.language, &state.text);
                        publish_diagnostics(&mut writer, &uri, &state.issues)?;
                    }
                }
            }
            "textDocument/didSave" => {
                let uri = params
                    .pointer("/textDocument/uri")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(uri) = uri {
                    let saved_text = params
                        .get("text")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    if let Some(state) = docs.get_mut(&uri) {
                        if let Some(t) = saved_text {
                            state.text = t;
                        }
                        state.issues = analyze_doc(&state.path, state.language, &state.text);
                        publish_diagnostics(&mut writer, &uri, &state.issues)?;
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params.pointer("/textDocument/uri").and_then(|v| v.as_str()) {
                    docs.remove(uri);
                    publish_diagnostics(&mut writer, uri, &[])?;
                }
            }
            "textDocument/codeAction" => {
                if let Some(req_id) = id {
                    let uri = params
                        .pointer("/textDocument/uri")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let start_line = params
                        .pointer("/range/start/line")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as usize
                        + 1;
                    let end_line = params
                        .pointer("/range/end/line")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(start_line.saturating_sub(1) as u64)
                        as usize
                        + 1;

                    let actions = docs
                        .get(uri)
                        .map(|state| build_code_actions(uri, state, start_line, end_line))
                        .unwrap_or_default();
                    write_lsp_response(&mut writer, req_id, Value::Array(actions))?;
                }
            }
            _ => {
                if let Some(req_id) = id {
                    write_lsp_response(&mut writer, req_id, Value::Null)?;
                }
            }
        }
    }

    Ok(())
}

fn analyze_doc(path: &Path, lang_opt: Option<Language>, text: &str) -> Vec<Issue> {
    let Some(lang) = lang_opt else {
        return Vec::new();
    };
    let filter = ConfigFile::load_from_dir(path)
        .and_then(|cfg| cfg.to_scan_filter().ok())
        .unwrap_or_default();
    if filter.ignore.is_path_ignored(path) {
        return Vec::new();
    }
    engine::analyze_source(path, lang, text, &filter)
}

fn build_code_actions(
    uri: &str,
    state: &DocState,
    start_line: usize,
    end_line: usize,
) -> Vec<Value> {
    let lines: Vec<&str> = state.text.lines().collect();
    let mut actions = Vec::new();
    let mut all_line_edits: Vec<(usize, String)> = Vec::new();

    // First collect sequential non-overlapping edits per line for Fix All
    let mut grouped: std::collections::BTreeMap<usize, Vec<&Issue>> =
        std::collections::BTreeMap::new();
    for issue in &state.issues {
        grouped.entry(issue.line).or_default().push(issue);
    }
    for (line_no, line_issues) in grouped {
        let line_idx = line_no.saturating_sub(1);
        let Some(&orig_line) = lines.get(line_idx) else {
            continue;
        };
        let mut working = orig_line.to_string();
        for issue in &line_issues {
            if let Some(edit) = fixer::suggest_fix_for_issue(issue, &working) {
                if line_no >= start_line && line_no <= end_line && working == orig_line {
                    let line_chars = orig_line.encode_utf16().count();
                    actions.push(json!({
                        "title": format!("EcoScan [{}]: {}", edit.rule_id, edit.title),
                        "kind": "quickfix",
                        "isPreferred": true,
                        "edit": {
                            "changes": {
                                uri: [{
                                    "range": {
                                        "start": { "line": line_idx, "character": 0 },
                                        "end": { "line": line_idx, "character": line_chars }
                                    },
                                    "newText": edit.new_line
                                }]
                            }
                        }
                    }));
                }
                working = edit.new_line;
            }
        }
        if working != orig_line {
            all_line_edits.push((line_idx, working));
        }
    }

    if !all_line_edits.is_empty() {
        let edits_json: Vec<Value> = all_line_edits
            .into_iter()
            .filter_map(|(line_idx, new_line)| {
                let line_chars = lines.get(line_idx)?.encode_utf16().count();
                Some(json!({
                    "range": {
                        "start": { "line": line_idx, "character": 0 },
                        "end": { "line": line_idx, "character": line_chars }
                    },
                    "newText": new_line
                }))
            })
            .collect();
        actions.push(json!({
            "title": format!("EcoScan: Fix all ({}) auto-fixable issues in file", edits_json.len()),
            "kind": "source.fixAll.ecoscan",
            "edit": {
                "changes": {
                    uri: edits_json
                }
            }
        }));
    }
    actions
}

fn publish_diagnostics<W: Write>(writer: &mut W, uri: &str, issues: &[Issue]) -> Result<()> {
    let diags: Vec<Value> = issues
        .iter()
        .map(|issue| {
            let lsp_sev = match issue.severity {
                Severity::Critical => 1,
                Severity::Major | Severity::Minor => 2,
                Severity::Info => 3,
            };
            let line0 = issue.line.saturating_sub(1);
            let col0 = issue.column.saturating_sub(1);
            let end0 = issue.end_column.saturating_sub(1).max(col0 + 1);
            json!({
                "range": {
                    "start": { "line": line0, "character": col0 },
                    "end": { "line": line0, "character": end0 }
                },
                "severity": lsp_sev,
                "code": issue.rule_id,
                "codeDescription": { "href": issue.source_ref },
                "source": "ecoscan",
                "message": format!(
                    "[{}] {} — Fix: {}",
                    issue.severity.enterprise_label(),
                    issue.message,
                    issue.recommendation
                )
            })
        })
        .collect();

    let payload = json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {
            "uri": uri,
            "diagnostics": diags
        }
    });
    write_lsp_frame(writer, &payload)
}

fn write_lsp_response<W: Write>(writer: &mut W, id: Value, result: Value) -> Result<()> {
    let payload = json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    });
    write_lsp_frame(writer, &payload)
}

fn write_lsp_frame<W: Write>(writer: &mut W, value: &Value) -> Result<()> {
    let body = serde_json::to_string(value)?;
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    writer.flush()?;
    Ok(())
}

fn read_lsp_message<R: BufRead>(reader: &mut R) -> Result<Option<Value>> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut header_line = String::new();
        let bytes_read = reader.read_line(&mut header_line)?;
        if bytes_read == 0 {
            return Ok(None);
        }
        let trimmed = header_line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((key, val)) = trimmed.split_once(':') {
            if key.trim().eq_ignore_ascii_case("Content-Length") {
                content_length = val.trim().parse::<usize>().ok();
            }
        }
    }

    let len = content_length.context("Missing Content-Length header in LSP message")?;
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    let parsed: Value = serde_json::from_slice(&buf)?;
    Ok(Some(parsed))
}

fn uri_to_path(uri: &str) -> PathBuf {
    let raw = uri.strip_prefix("file://").unwrap_or(uri);
    PathBuf::from(raw.replace("%20", " "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn frame(v: Value) -> String {
        let s = v.to_string();
        format!("Content-Length: {}\r\n\r\n{}", s.len(), s)
    }

    #[test]
    fn lsp_publishes_diagnostics_and_quickfix_code_action() {
        let input_stream = [
            frame(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}})),
            frame(json!({
                "jsonrpc":"2.0",
                "method":"textDocument/didOpen",
                "params":{
                    "textDocument":{
                        "uri":"file:///tmp/demo.html",
                        "languageId":"html",
                        "version":1,
                        "text":"<html><body><img src=\"a.webp\"></body></html>"
                    }
                }
            })),
            frame(json!({
                "jsonrpc":"2.0",
                "id":2,
                "method":"textDocument/codeAction",
                "params":{
                    "textDocument":{"uri":"file:///tmp/demo.html"},
                    "range":{"start":{"line":0,"character":0},"end":{"line":0,"character":40}},
                    "context":{"diagnostics":[]}
                }
            })),
            frame(json!({"jsonrpc":"2.0","id":3,"method":"shutdown"})),
            frame(json!({"jsonrpc":"2.0","method":"exit"})),
        ]
        .concat();

        let mut output_bytes = Vec::new();
        run_lsp_loop(Cursor::new(input_stream.as_bytes()), &mut output_bytes).unwrap();
        let out_str = String::from_utf8_lossy(&output_bytes);
        assert!(out_str.contains("ecoscan-lsp"));
        assert!(out_str.contains("textDocument/publishDiagnostics"));
        assert!(out_str.contains("GSF-02"));
        assert!(out_str.contains("loading=\\\"lazy\\\""));
        assert!(out_str.contains("source.fixAll.ecoscan"));
    }

    #[test]
    fn lsp_loads_ancestor_config_and_respects_ignores() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join(".ecoscan.toml"), "ignore = [\"GSF-02\"]\n").unwrap();
        let nested = dir.path().join("web/views/page.html");
        std::fs::create_dir_all(nested.parent().unwrap()).unwrap();
        let issues = analyze_doc(&nested, Some(Language::Html), "<img src=\"pic.webp\">");
        assert!(issues.iter().all(|i| i.rule_id != "GSF-02"));
    }
}
