//! Bundled JSON-RPC 2.0 MCP stdio bridge connecting Antigravity, Claude, and Codex
//! to the live EOD Creation Kit session over local Unix socket `studio.sock` (`PLAT-AGENT-01`).

use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use eod_bridge::send_studio_agent_request;
use serde_json::{json, Value};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let socket_path = args
        .windows(2)
        .find(|w| w[0] == "--socket")
        .map(|w| PathBuf::from(&w[1]))
        .unwrap_or_else(default_studio_socket_path);

    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": {"code": -32700, "message": format!("parse error: {e}")}
                });
                let _ = writeln!(stdout, "{err}");
                let _ = stdout.flush();
                continue;
            }
        };
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let resp = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "eod-kit-mcp", "version": "1.0.0" }
                }
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "tools": [
                        {
                            "name": "eod_scene_status",
                            "description": "Returns the active EOD Creation Kit scene snapshot.",
                            "inputSchema": { "type": "object", "properties": {} }
                        },
                        {
                            "name": "eod_exec_command",
                            "description": "Executes a schema-validated StudioCommand live as 1 atomic Undo step.",
                            "inputSchema": {
                                "type": "object",
                                "required": ["command"],
                                "properties": { "command": { "type": "object" } }
                            }
                        }
                    ]
                }
            }),
            "tools/call" => handle_tool_call(&id, req.get("params"), &socket_path),
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32601, "message": format!("method not found: {method}")}
            }),
        };
        let _ = writeln!(stdout, "{resp}");
        let _ = stdout.flush();
    }
}

fn handle_tool_call(id: &Value, params: Option<&Value>, socket_path: &PathBuf) -> Value {
    let name = params
        .and_then(|p| p.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let args = params.and_then(|p| p.get("arguments"));
    let sock_req = match name {
        "eod_scene_status" => json!({"op": "studio/status"}),
        "eod_exec_command" => {
            let cmd = args
                .and_then(|a| a.get("command"))
                .cloned()
                .unwrap_or(Value::Null);
            json!({"op": "studio/exec", "command": cmd})
        }
        other => {
            return json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32602, "message": format!("unknown tool: {other}")}
            });
        }
    };
    match send_studio_agent_request(socket_path, &sock_req) {
        Ok(res) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "content": [{ "type": "text", "text": res.to_string() }]
            }
        }),
        Err(e) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": -32000, "message": format!("studio socket error: {e}")}
        }),
    }
}

fn default_studio_socket_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join("Library/Caches/EODCreationKit/studio.sock")
}
