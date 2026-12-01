// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `tpt mcp`: a Model Context Protocol server over stdio.
//!
//! It speaks newline-delimited JSON-RPC 2.0 on stdin and stdout, which is the MCP
//! stdio transport. It exposes three tools that run the real engines on a model:
//!
//! - `takeoff`: the bundled takeoff pack over a model, as JSON or CSV lines.
//! - `verify`: a declarative rule set (file, installed id, or inline JSON) over a model.
//! - `estimate`: a priced estimate (totals and line items as text), from a cost database CSV.
//!
//! The server is read-only: no tool writes a file.
//!
//! Logs and diagnostics go to stderr only, because stdout carries the protocol.

use std::io::{BufRead, Write};
use std::process::ExitCode;

use serde_json::{json, Value};
use tpt_c_model::Project;
use tpt_c_qto_pack::{Inputs, Pack, GENERIC_PACK_JSON};
use tpt_c_verify::declarative::DeclarativeRuleSet;

/// The protocol version this server implements.
const PROTOCOL_VERSION: &str = "2024-11-05";

const ERR_PARSE: i64 = -32700;
const ERR_METHOD_NOT_FOUND: i64 = -32601;

/// Run the server until stdin closes.
pub fn run() -> ExitCode {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else {
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(response) = handle_line(&line) {
            if writeln!(stdout, "{response}").is_err() || stdout.flush().is_err() {
                break;
            }
        }
    }
    ExitCode::SUCCESS
}

/// Handle one line of input. Returns the response line, or `None` for a notification.
pub fn handle_line(line: &str) -> Option<String> {
    let response = match serde_json::from_str::<Value>(line) {
        Ok(message) => handle_message(&message)?,
        Err(e) => error_response(Value::Null, ERR_PARSE, &format!("parse error: {e}")),
    };
    Some(response.to_string())
}

/// Handle one parsed message. `None` for notifications, which get no reply.
fn handle_message(message: &Value) -> Option<Value> {
    let id = message.get("id").cloned()?;
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        return Some(error_response(id, -32600, "invalid request: no method"));
    };
    let params = message.get("params").cloned().unwrap_or(json!({}));
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "tpt", "version": env!("CARGO_PKG_VERSION") },
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_specs() })),
        "tools/call" => Ok(call_tool_response(&params)),
        _ => Err((ERR_METHOD_NOT_FOUND, format!("method not found: {method}"))),
    };
    Some(match result {
        Ok(value) => json!({ "jsonrpc": "2.0", "id": id, "result": value }),
        Err((code, message)) => error_response(id, code, &message),
    })
}

fn error_response(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// The `tools/call` result: tool failures are reported inside the result, with
/// `isError`, as MCP expects, rather than as protocol errors.
fn call_tool_response(params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    let outcome = match name {
        "takeoff" => takeoff_tool(&args),
        "verify" => verify_tool(&args),
        "estimate" => estimate_tool(&args),
        other => Err(format!("unknown tool: {other}")),
    };
    match outcome {
        Ok(text) => json!({ "content": [{ "type": "text", "text": text }], "isError": false }),
        Err(text) => json!({ "content": [{ "type": "text", "text": text }], "isError": true }),
    }
}

fn tool_specs() -> Value {
    json!([
        {
            "name": "takeoff",
            "description": "Run the bundled takeoff pack (tpt/generic-takeoff) over a neutral model and return the rule lines. Quantities are model-level; earthworks need grids and are not run here.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "model_path": { "type": "string", "description": "Path to a neutral model JSON file." },
                    "model_json": { "type": "string", "description": "The neutral model JSON, inline." },
                    "format": { "type": "string", "enum": ["json", "csv"], "description": "Output format (default json)." }
                }
            }
        },
        {
            "name": "verify",
            "description": "Check a neutral model against a declarative rule set and return the compliance report as JSON. The report names the rule set id and version.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "model_path": { "type": "string" },
                    "model_json": { "type": "string" },
                    "rules": { "type": "string", "description": "A rule-set file path, or an installed id such as acme/walls@0.1.0." },
                    "rules_json": { "type": "string", "description": "A rule set as inline JSON, instead of `rules`." }
                }
            }
        },
        {
            "name": "estimate",
            "description": "Price a model against a cost database CSV and return the totals and line items as text. Read-only: no file is written. Use the CLI (tpt estimate) to write an .xlsx.",
            "inputSchema": {
                "type": "object",
                "required": ["cost_db"],
                "properties": {
                    "model_path": { "type": "string" },
                    "model_json": { "type": "string" },
                    "cost_db": { "type": "string", "description": "Path to the cost database CSV." }
                }
            }
        }
    ])
}

/// The model named by `model_path` or given inline as `model_json`.
fn load_model(args: &Value) -> Result<Project, String> {
    let text = match (
        args.get("model_path").and_then(Value::as_str),
        args.get("model_json").and_then(Value::as_str),
    ) {
        (Some(path), _) => {
            std::fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?
        }
        (None, Some(json)) => json.to_string(),
        (None, None) => return Err("give model_path or model_json".into()),
    };
    serde_json::from_str(&text).map_err(|e| format!("model JSON: {e}"))
}

fn takeoff_tool(args: &Value) -> Result<String, String> {
    let project = load_model(args)?;
    let pack = Pack::from_bytes(GENERIC_PACK_JSON.as_bytes()).map_err(|e| e.to_string())?;
    let inputs = Inputs {
        project: &project,
        openings: &[],
        grids: None,
    };
    let run = tpt_c_qto_pack::run(&pack, &inputs).map_err(|e| e.to_string())?;
    let mut text = match args.get("format").and_then(Value::as_str).unwrap_or("json") {
        "json" => tpt_c_qto_export::to_json_with_provenance(
            &run.lines,
            &run.pack.id,
            &run.pack.version,
            &run.pack.sha256,
        )
        .map_err(|e| e.to_string())?,
        "csv" => tpt_c_qto_export::to_csv(&run.lines).map_err(|e| e.to_string())?,
        other => return Err(format!("unknown format `{other}`; use json or csv")),
    };
    if !run.skipped.is_empty() {
        text.push_str(&format!(
            "\n# skipped rules (need grids): {}",
            run.skipped.join(", ")
        ));
    }
    Ok(text)
}

fn verify_tool(args: &Value) -> Result<String, String> {
    let project = load_model(args)?;
    let set: DeclarativeRuleSet = match (
        args.get("rules").and_then(Value::as_str),
        args.get("rules_json").and_then(Value::as_str),
    ) {
        (Some(arg), _) => crate::rules_cli::resolve(&crate::rules_cli::rules_dir(None), arg)?,
        (None, Some(text)) => DeclarativeRuleSet::from_json(text).map_err(|e| e.to_string())?,
        (None, None) => return Err("give rules (a file or installed id) or rules_json".into()),
    };
    let built = set.build().map_err(|e| e.to_string())?;
    let report = tpt_c_verify::verify(&project, &built);
    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())
}

/// The name of an estimate line: the cost code, followed by the cost database title
/// when that title is different from the code (the builder falls back to the code).
fn line_label(code: &str, description: &str) -> String {
    if description.is_empty() || description == code {
        code.to_string()
    } else {
        format!("{code} {description}")
    }
}

/// A quantity with its unit, in SI base units: metres, square metres, cubic metres,
/// each, kilograms, or hours.
fn quantity_label(q: &tpt_c_model::Quantity) -> String {
    use tpt_c_model::Quantity;
    let value = q.base_value();
    match q {
        Quantity::Length(_) => format!("{value:.3} m"),
        Quantity::Area(_) => format!("{value:.3} m²"),
        Quantity::Volume(_) => format!("{value:.3} m³"),
        Quantity::Count(_) => format!("{value:.0} each"),
        Quantity::Mass(_) => format!("{value:.3} kg"),
        Quantity::Duration(_) => format!("{value:.2} h"),
    }
}

fn estimate_tool(args: &Value) -> Result<String, String> {
    let project = load_model(args)?;
    let cost_db = args
        .get("cost_db")
        .and_then(Value::as_str)
        .ok_or("give cost_db (path to the cost database CSV)")?;
    let db = crate::read_rates(cost_db)?;
    let builder =
        tpt_c_estimating::EstimateBuilder::new(format!("Estimate — {}", project.name), "USD")
            .for_project(&project)
            .with_database(db);
    let estimate = builder
        .from_project(&project)
        .map_err(|e| format!("estimate failed: {e}"))?;
    let totals = estimate.totals().map_err(|e| e.to_string())?;
    let mut text = format!(
        "Estimate for {}: {} line item(s), subtotal {:.2} {}, total {:.2} {}\n",
        project.name,
        estimate.line_items.len(),
        totals.subtotal.amount(),
        estimate.currency,
        totals.total.amount(),
        estimate.currency
    );
    for item in &estimate.line_items {
        text.push_str(&format!(
            "{}. {}: {} at {:.2} {} = {:.2} {}\n",
            item.number,
            line_label(&item.code.code, &item.description),
            quantity_label(&item.quantity),
            item.unit_rate.amount(),
            estimate.currency,
            item.extension.amount(),
            estimate.currency
        ));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(message: Value) -> Value {
        let line = message.to_string();
        serde_json::from_str(&handle_line(&line).expect("a reply")).expect("reply is JSON")
    }

    fn golden_model_path() -> String {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../test-data/golden/sample-model.json"
        )
        .to_string()
    }

    #[test]
    fn initialize_reports_the_protocol_and_tools_capability() {
        let r = call(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}));
        assert_eq!(r["id"], 1);
        assert_eq!(r["result"]["protocolVersion"], PROTOCOL_VERSION);
        assert!(r["result"]["capabilities"]["tools"].is_object());
        assert_eq!(r["result"]["serverInfo"]["name"], "tpt");
    }

    #[test]
    fn notifications_get_no_reply() {
        let line = json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string();
        assert!(handle_line(&line).is_none());
    }

    #[test]
    fn tools_list_names_the_three_engines() {
        let r = call(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
        let names: Vec<&str> = r["result"]["tools"]
            .as_array()
            .expect("array")
            .iter()
            .map(|t| t["name"].as_str().expect("name"))
            .collect();
        assert_eq!(names, vec!["takeoff", "verify", "estimate"]);
    }

    #[test]
    fn unknown_method_and_bad_json_are_protocol_errors() {
        let r = call(json!({"jsonrpc": "2.0", "id": 3, "method": "nope"}));
        assert_eq!(r["error"]["code"], ERR_METHOD_NOT_FOUND);
        let parsed = handle_line("{not json").expect("a reply");
        let v: Value = serde_json::from_str(&parsed).expect("JSON");
        assert_eq!(v["error"]["code"], ERR_PARSE);
    }

    #[test]
    fn takeoff_runs_the_bundled_pack_over_a_model_file() {
        let r = call(json!({
            "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": { "name": "takeoff", "arguments": { "model_path": golden_model_path() } }
        }));
        assert_eq!(r["result"]["isError"], false, "{r}");
        let text = r["result"]["content"][0]["text"].as_str().expect("text");
        assert!(text.contains("tpt/generic-takeoff"), "{text}");
    }

    #[test]
    fn a_missing_model_is_a_tool_error_not_a_protocol_error() {
        let r = call(json!({
            "jsonrpc": "2.0", "id": 5, "method": "tools/call",
            "params": { "name": "takeoff", "arguments": {} }
        }));
        assert!(r.get("error").is_none());
        assert_eq!(r["result"]["isError"], true);
    }

    #[test]
    fn verify_accepts_an_inline_rule_set() {
        let rules = json!({
            "meta": {"id": "demo/inline", "version": "0.1.0", "title": "Inline", "source": "convention"},
            "rules": []
        })
        .to_string();
        let r = call(json!({
            "jsonrpc": "2.0", "id": 6, "method": "tools/call",
            "params": { "name": "verify", "arguments": {
                "model_path": golden_model_path(), "rules_json": rules } }
        }));
        assert_eq!(r["result"]["isError"], false, "{r}");
        let text = r["result"]["content"][0]["text"].as_str().expect("text");
        assert!(text.contains("demo/inline"), "{text}");
    }

    #[test]
    fn estimate_is_read_only_and_returns_totals_as_text() {
        let rates = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../test-data/golden/rates.csv"
        );
        let r = call(json!({
            "jsonrpc": "2.0", "id": 8, "method": "tools/call",
            "params": { "name": "estimate", "arguments": {
                "model_path": golden_model_path(), "cost_db": rates } }
        }));
        assert_eq!(r["result"]["isError"], false, "{r}");
        let text = r["result"]["content"][0]["text"].as_str().expect("text");
        assert!(text.contains("subtotal"), "{text}");
        assert!(text.contains("total"), "{text}");
        assert!(text.contains(" at ") && text.contains(" = "), "{text}");
    }

    #[test]
    fn an_output_path_is_not_accepted_by_estimate() {
        let schema = tool_specs();
        let estimate = schema
            .as_array()
            .expect("array")
            .iter()
            .find(|t| t["name"] == "estimate")
            .expect("estimate tool");
        assert!(estimate["inputSchema"]["properties"]
            .get("output")
            .is_none());
    }

    #[test]
    fn unknown_tool_is_a_tool_error() {
        let r = call(json!({
            "jsonrpc": "2.0", "id": 7, "method": "tools/call",
            "params": { "name": "nope", "arguments": {} }
        }));
        assert_eq!(r["result"]["isError"], true);
    }
}
