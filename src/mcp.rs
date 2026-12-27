//! Bounded, local, read-only stdio MCP tool. No filesystem, network, model or process access.
use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};

const MODERN: &str = "2026-07-28";
const LEGACY: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const TOOL: &str = "review_task";
const MAX_FRAME: u64 = 512 * 1024;
const MAX_PROMPT: usize = 64 * 1024;
const INSTRUCTIONS: &str = "Use review_task to classify the user's coding task and review scope and effort before expensive or high-risk work. Advisory only: do not change the user's model, provider, permissions or prompt automatically.";
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";

fn info() -> Value {
    json!({"name":"preagent","version":env!("CARGO_PKG_VERSION")})
}
fn supported() -> Vec<&'static str> {
    std::iter::once(MODERN)
        .chain(LEGACY.iter().copied())
        .collect()
}
fn ok(id: &Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
fn err(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
fn tool_result(text: &str, error: bool, modern: bool) -> Value {
    let mut result = json!({"content":[{"type":"text","text":text}],"isError":error});
    if modern {
        result["resultType"] = json!("complete");
    }
    result
}

fn list(modern: bool) -> Value {
    let mut result = json!({"tools":[{
        "name":TOOL,"title":"Review coding task",
        "description":"Classify complexity and suggest effort and prompt checks without changing the model, provider, prompt, or files. No AI calls.",
        "inputSchema":{"type":"object","properties":{
            "prompt":{"type":"string","description":"Original coding task, no secrets (max 64 KiB UTF-8)","minLength":1,"maxLength":65536},
            "budget":{"type":"string","enum":["conserve","balanced","quality"],"description":"Optional user preference; no actual usage or pricing is inspected"}
        },"required":["prompt"],"additionalProperties":false},
        "annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}
    }]});
    if modern {
        result["resultType"] = json!("complete");
        result["ttlMs"] = json!(300000);
        result["cacheScope"] = json!("public");
    }
    result
}

fn call(params: &Value, modern: bool) -> Value {
    let Some(args) = params.get("arguments").and_then(Value::as_object) else {
        return tool_result("arguments must be an object", true, modern);
    };
    if args
        .keys()
        .any(|k| !matches!(k.as_str(), "prompt" | "budget"))
    {
        return tool_result(
            "unknown argument; only prompt and budget are accepted",
            true,
            modern,
        );
    }
    let Some(prompt) = args.get("prompt").and_then(Value::as_str) else {
        return tool_result("prompt must be a string", true, modern);
    };
    if prompt.trim().is_empty() || prompt.len() > MAX_PROMPT || prompt.contains('\0') {
        return tool_result(
            "prompt must be non-empty UTF-8, at most 64 KiB, without NUL",
            true,
            modern,
        );
    }
    let budget = match args.get("budget") {
        None => "balanced",
        Some(value) => match value.as_str() {
            Some("conserve") => "conserve",
            Some("balanced") => "balanced",
            Some("quality") => "quality",
            _ => return tool_result("budget must be conserve, balanced or quality", true, modern),
        },
    };
    // No Git probing or process execution. Only the caller's explicit task is analyzed.
    let decision = crate::router::classify(prompt, &crate::context::RepoContext::default());
    let routing_tier = crate::auto_policy::effective_tier(&decision);
    let advice = match (budget, routing_tier) {
        ("conserve", crate::router::Tier::Simple) => "Use low effort if the narrow scope is confirmed.",
        ("conserve", _) => "Conserve usage by narrowing the task; do not lower effort below the indicated risk tier.",
        ("quality", _) => "Prioritize verification and sufficient effort; increase only if the task needs it.",
        _ => "Use the suggested effort as a starting point; confirm scope before selecting a model.",
    };
    let report = json!({
        "intent":decision.intent.as_str(),
        "tier":decision.tier.as_str(),
        "uncertain":decision.uncertain,
        "suggested_effort":routing_tier.suggested_effort(),
        "routing_tier":routing_tier.as_str(),
        "suggested_delegate":format!("preagent-{}",routing_tier.as_str()),
        "delegation_requires_configured_role":true,
        "reasons":decision.reasons,
        "investigation_hint":decision.investigation_hint,
        "budget_preference":budget,
        "budget_advice":advice,
        "prompt_review":crate::prompt_review::text(&decision),
        "advisory_only":true,
        "model_override":null,
        "provider_override":null,
        "usage_balance_known":false
    });
    tool_result(&report.to_string(), false, modern)
}

#[derive(Default)]
struct Server {
    initialized: bool,
}

impl Server {
    fn dispatch(&mut self, value: Value) -> Option<Value> {
        let id = value.get("id").cloned().unwrap_or(Value::Null);
        if !value.is_object()
            || value.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
            || value.get("method").and_then(Value::as_str).is_none()
            || !(id.is_null() || id.is_string() || id.is_i64() || id.is_u64())
        {
            return Some(err(&Value::Null, -32600, "Invalid request"));
        }
        let method = value["method"].as_str().unwrap();
        if value.get("id").is_none() {
            // Notifications are never acknowledged or allowed to execute tools.
            if method == "notifications/initialized" { /* legacy initialization was accepted */ }
            return None;
        }
        if id.is_null() {
            return Some(err(&id, -32600, "Invalid request id"));
        }
        let params = value.get("params").unwrap_or(&Value::Null);
        let version = params
            .get("_meta")
            .and_then(|m| m.get(VERSION_KEY))
            .and_then(Value::as_str);
        let modern = version == Some(MODERN);
        // Discovery uses the same explicit version check as tool requests.
        // Keep bare probes compatible and legacy initialize negotiation separate.
        if method != "initialize" {
            if let Some(requested) = version.filter(|&v| v != MODERN) {
                return Some(json!({
                    "jsonrpc": "2.0", "id": id,
                    "error": {
                        "code": -32022, "message": "Unsupported protocol version",
                        "data": {"supported": supported(), "requested": requested}
                    }
                }));
            }
        }
        let result = if method == "server/discover" {
            json!({"supportedVersions":supported(),"capabilities":{"tools":{}},"instructions":INSTRUCTIONS,
                   "_meta":{"io.modelcontextprotocol/serverInfo":info()},"ttlMs":0,"cacheScope":"private","resultType":"complete"})
        } else if method == "initialize" {
            let requested = params.get("protocolVersion").and_then(Value::as_str);
            if requested.is_none() {
                return Some(err(&id, -32602, "protocolVersion is required"));
            }
            let selected = requested
                .filter(|v| LEGACY.contains(v))
                .unwrap_or(LEGACY[0]);
            self.initialized = true;
            json!({"protocolVersion":selected,"serverInfo":info(),"capabilities":{"tools":{}},"instructions":INSTRUCTIONS})
        } else {
            if !modern && !self.initialized && method != "ping" {
                return Some(err(
                    &id,
                    -32000,
                    "Initialize a legacy session or send modern protocol metadata",
                ));
            }
            match method {
                "ping" => json!({}),
                "tools/list" => {
                    if params.get("cursor").is_some_and(|c| !c.is_null()) {
                        return Some(err(&id, -32602, "No pagination cursor is supported"));
                    }
                    list(modern)
                }
                "tools/call" => {
                    if params.get("name").and_then(Value::as_str) != Some(TOOL) {
                        return Some(err(&id, -32602, "Unknown tool"));
                    }
                    call(params, modern)
                }
                _ => return Some(err(&id, -32601, "Method not found")),
            }
        };
        Some(ok(&id, result))
    }
}

pub fn serve(mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut server = Server::default();
    loop {
        let mut frame = Vec::new();
        let n = (&mut input)
            .take(MAX_FRAME + 1)
            .read_until(b'\n', &mut frame)?;
        if n == 0 {
            return Ok(());
        }
        if n as u64 > MAX_FRAME {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "MCP input exceeds frame limit",
            ));
        }
        if !frame.ends_with(b"\n") {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "incomplete MCP frame",
            ));
        }
        if frame.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let response = match serde_json::from_slice::<Value>(&frame) {
            Ok(value) => server.dispatch(value),
            Err(_) => Some(err(&Value::Null, -32700, "Parse error")),
        };
        if let Some(response) = response {
            serde_json::to_writer(&mut output, &response)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovery_rejects_an_unsupported_version_without_opening_a_session() {
        let mut server = Server::default();
        let probe = |id: &str, version: &str| {
            json!({
                "jsonrpc": "2.0", "id": id, "method": "server/discover",
                "params": {"_meta": {
                    (VERSION_KEY): version,
                    "io.modelcontextprotocol/clientCapabilities": {}
                }}
            })
        };
        let refused = server.dispatch(probe("old", "1900-01-01")).unwrap();
        assert_eq!(refused["id"], "old");
        assert!(refused.get("result").is_none());
        assert_eq!(refused["error"]["code"], -32022);
        assert_eq!(refused["error"]["data"]["requested"], "1900-01-01");

        let retry = server.dispatch(probe("retry", MODERN)).unwrap();
        assert_eq!(retry["id"], "retry");
        assert_eq!(retry["result"]["resultType"], "complete");
        assert_eq!(
            retry["result"]["supportedVersions"],
            refused["error"]["data"]["supported"]
        );
        assert_eq!(retry["result"]["supportedVersions"][0], MODERN);
        assert!(!server.initialized);
    }

    #[test]
    fn legacy_and_modern_have_advisory_results() {
        let mut s = Server::default();
        let init = s.dispatch(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}})).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
        assert!(s
            .dispatch(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
            .is_none());
        let discovery = s
            .dispatch(json!({"jsonrpc":"2.0","id":2,"method":"server/discover"}))
            .unwrap();
        assert_eq!(discovery["result"]["supportedVersions"][0], MODERN);
        let request = json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"_meta":{(VERSION_KEY):MODERN},"name":TOOL,"arguments":{"prompt":"Fix authentication vulnerability","budget":"conserve"}}});
        let result = s.dispatch(request).unwrap();
        let content: Value =
            serde_json::from_str(result["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(content["tier"], "complex");
        assert_eq!(content["suggested_effort"], "high");
        assert_eq!(content["suggested_delegate"], "preagent-complex");
        assert_eq!(content["delegation_requires_configured_role"], true);
        assert_eq!(content["advisory_only"], true);
        assert!(content["model_override"].is_null());
        assert_eq!(result["result"]["resultType"], "complete");
    }
    #[test]
    fn mixed_documentation_and_debugging_suggest_standard_delegate() {
        let result = call(
            &json!({"arguments":{"prompt":"Fix a README typo and repair the worker crash"}}),
            false,
        );
        let report: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(report["routing_tier"], "standard");
        assert_eq!(report["suggested_effort"], "medium");
        assert_eq!(report["suggested_delegate"], "preagent-standard");
        assert!(report["model_override"].is_null());
        assert!(report["provider_override"].is_null());
    }
    #[test]
    fn malformed_and_untrusted_input_is_bounded() {
        let mut s = Server::default();
        assert_eq!(
            s.dispatch(json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}))
                .unwrap()["error"]["code"],
            -32000
        );
        assert_eq!(s.dispatch(json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"_meta":{(VERSION_KEY):"invalid"}}})).unwrap()["error"]["code"],-32022);
        assert_eq!(
            call(&json!({"arguments":{"prompt":"x","command":"run"}}), true)["isError"],
            true
        );
        assert_eq!(
            call(
                &json!({"arguments":{"prompt":"x".repeat(MAX_PROMPT+1)}}),
                false
            )["isError"],
            true
        );
        let mut output = Vec::new();
        assert!(serve(
            std::io::Cursor::new(vec![b'x'; MAX_FRAME as usize + 1]),
            &mut output
        )
        .is_err());
        assert!(output.is_empty());
        serve(std::io::Cursor::new(b"bad json\n"), &mut output).unwrap();
        assert!(String::from_utf8(output).unwrap().contains("-32700"));
    }
}
