use super::{Result, Session, only, schema};
use crate::memory::input;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

enum Phase {
    New,
    Initializing,
    Ready,
}

pub(super) fn run(session: &mut Session<'_>) -> Result<()> {
    let mut output = io::stdout().lock();
    let mut phase = Phase::New;
    for line in io::stdin().lock().split(b'\n') {
        let line = line?;
        // Three wrapper objects surround a memory record. Its own depth
        // limit is enforced again by the shared record validator.
        let request = std::str::from_utf8(&line)
            .ok()
            .and_then(|s| input::parse(s, 103).ok());
        let response = match request {
            Some(request) => dispatch(session, &mut phase, request),
            None => Some(error(&Value::Null, -32700, "Invalid JSON")),
        };
        if let Some(response) = response {
            writeln!(output, "{response}")?;
            output.flush()?;
        }
    }
    Ok(())
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0", "id":id, "error":{"code":code, "message":message}})
}

fn dispatch(session: &mut Session<'_>, phase: &mut Phase, request: Value) -> Option<Value> {
    let Some(method) = request["method"].as_str() else {
        return Some(error(&Value::Null, -32600, "Invalid request"));
    };
    if request["jsonrpc"] != "2.0"
        || only(&request, &["jsonrpc", "method", "id", "params"]).is_err()
    {
        return Some(error(&Value::Null, -32600, "Invalid request"));
    }
    let empty = json!({});
    let params = request.get("params").unwrap_or(&empty);
    let valid_params = params.is_object() && params.get("_meta").is_none_or(Value::is_object);
    let Some(id) = request.get("id") else {
        if method == "notifications/initialized"
            && matches!(phase, Phase::Initializing)
            && valid_params
            && only(params, &["_meta"]).is_ok()
        {
            *phase = Phase::Ready;
        }
        // Never execute a tool sent as a notification.
        return None;
    };
    if !id.is_string() && !id.is_i64() && !id.is_u64() {
        return Some(error(&Value::Null, -32600, "Invalid request ID"));
    }
    let invalid = || Some(error(id, -32602, "Invalid params"));
    if !valid_params {
        return invalid();
    }
    let result = match method {
        "initialize" if matches!(phase, Phase::New) => {
            let Some(version) = params["protocolVersion"].as_str() else {
                return invalid();
            };
            if only(
                params,
                &["protocolVersion", "capabilities", "clientInfo", "_meta"],
            )
            .is_err()
                || !params["capabilities"].is_object()
                || !params["clientInfo"]["name"].is_string()
                || !params["clientInfo"]["version"].is_string()
            {
                return invalid();
            }
            let version = match version {
                "2024-11-05" | "2025-06-18" => version,
                _ => "2025-11-25",
            };
            *phase = Phase::Initializing;
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name":"sencias", "version":env!("CARGO_PKG_VERSION")}
            })
        }
        "ping" if only(params, &["_meta"]).is_ok() => empty,
        "ping" | "initialize" => return invalid(),
        _ if !matches!(phase, Phase::Ready) => {
            return Some(error(id, -32002, "Server not initialized"));
        }
        "tools/list" => {
            if only(params, &["_meta"]).is_err() {
                return invalid();
            }
            schema::list()
        }
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return invalid();
            };
            let args = params.get("arguments").unwrap_or(&empty);
            if only(params, &["name", "arguments", "_meta"]).is_err() || !args.is_object() {
                return invalid();
            }
            let (failed, text) = match session.call(name, args) {
                Ok(result) => (false, result.to_string()),
                Err(err) => (true, err.to_string()),
            };
            json!({"content":[{"type":"text", "text":text}], "isError":failed})
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0", "id":id, "result":result}))
}
