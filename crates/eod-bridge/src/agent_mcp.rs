//! The assistant side of the door: MCP over standard input and output (`PLAT-AGENT-01`).

use crate::agent_socket::call_studio_tool;
use crate::agent_tools::{all_tools, GUIDE};
use base64::prelude::{Engine, BASE64_STANDARD};
use serde_json::{json, Value};
use std::path::Path;

/// The reply to one line, or `None` when it asks for none.
pub fn mcp_reply(line: &str, socket: &Path) -> Option<Value> {
    let request: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}})),
    };
    let id = request.get("id")?.clone();
    let method = request["method"].as_str().unwrap_or_default();
    let result = match method {
        "initialize" => json!({
            "protocolVersion": request["params"]["protocolVersion"].as_str().unwrap_or("2024-11-05"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "eod-creation-kit", "version": env!("CARGO_PKG_VERSION")},
            "instructions": GUIDE,
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": all_tools()}),
        "tools/call" => tool_result(&request["params"], socket),
        _ => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unknown method {method}")}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn tool_result(params: &Value, socket: &Path) -> Value {
    match call_studio_tool(socket, params["name"].as_str().unwrap_or_default(), &params["arguments"]) {
        Ok(said) => {
            let mut content = vec![json!({"type": "text", "text": said.text})];
            content.extend(said.png.map(|p| json!({"type": "image", "mimeType": "image/png", "data": BASE64_STANDARD.encode(p)})));
            json!({"content": content, "isError": said.failed})
        }
        Err(why) => json!({"content": [{"type": "text", "text": why}], "isError": true}),
    }
}
