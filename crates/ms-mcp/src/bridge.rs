//! The MCP server Claude Code starts: JSON-RPC over stdin and stdout, one message per line.
//! Protocol requests are answered here; tool calls go to the app.
use crate::link::{endpoint_path, AppLink};
use crate::tools::{list, INSTRUCTIONS};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::Path;

/// Newest first. A client asking for one of these gets it; any other gets the newest.
const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Where tool calls go. The app in production, a fake in tests.
pub trait Forward {
    fn call(&mut self, tool: &str, args: Value) -> Value;
}

impl Forward for AppLink {
    fn call(&mut self, tool: &str, args: Value) -> Value {
        AppLink::call(self, tool, args)
    }
}

/// Entry point for `material-studio --mcp [--no-launch]`. Returns the exit code.
pub fn main(args: &[String]) -> i32 {
    let launch = if args.iter().any(|a| a == "--no-launch") { None } else { std::env::current_exe().ok() };
    let mut link = AppLink::new(endpoint_path(), launch);
    let cwd = std::env::current_dir().unwrap_or_default();
    match run(std::io::stdin().lock(), std::io::stdout().lock(), &mut link, &cwd) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("material-studio --mcp: {e}");
            1
        }
    }
}

pub fn run(input: impl BufRead, mut output: impl Write, fwd: &mut dyn Forward, cwd: &Path) -> std::io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = handle(&line, fwd, cwd) {
            let mut bytes = serde_json::to_vec(&reply).expect("JSON values serialize");
            bytes.push(b'\n');
            output.write_all(&bytes)?;
            output.flush()?;
        }
    }
    Ok(())
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The reply to one message, if it needs one.
pub fn handle(line: &str, fwd: &mut dyn Forward, cwd: &Path) -> Option<Value> {
    let msg: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return Some(error(Value::Null, -32700, "Parse error")),
    };
    // Notifications have no id and get no reply; replies to our requests have no method.
    let (Some(id), Some(method)) = (msg.get("id").cloned(), msg.get("method").and_then(Value::as_str)) else {
        return None;
    };
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = PROTOCOL_VERSIONS.iter().find(|v| **v == asked).unwrap_or(&PROTOCOL_VERSIONS[0]);
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "material-studio", "title": "Material Studio", "version": env!("CARGO_PKG_VERSION")},
                "instructions": INSTRUCTIONS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": list()}),
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return Some(error(id, -32602, "tools/call needs a tool name"));
            };
            if !list().iter().any(|t| t["name"] == name) {
                return Some(error(id, -32602, &format!("Unknown tool: {name}")));
            }
            let mut args = params.get("arguments").cloned().unwrap_or(json!({}));
            absolutize(&mut args, cwd);
            fwd.call(name, args)
        }
        "resources/list" => json!({"resources": []}),
        "prompts/list" => json!({"prompts": []}),
        _ => return Some(error(id, -32601, &format!("Method not found: {method}"))),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// The app's working directory is not the agent's, so relative paths are resolved here.
fn absolutize(args: &mut Value, cwd: &Path) {
    for key in ["path", "project"] {
        let Some(s) = args.get(key).and_then(Value::as_str) else { continue };
        let p = match s.strip_prefix("~/") {
            Some(rest) => std::env::var_os("HOME").map(|h| Path::new(&h).join(rest)),
            None => Some(cwd.join(s)), // Joining an absolute path replaces cwd.
        };
        if let Some(p) = p {
            args[key] = json!(p.to_string_lossy());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(Vec<(String, Value)>);
    impl Forward for Fake {
        fn call(&mut self, tool: &str, args: Value) -> Value {
            self.0.push((tool.into(), args));
            json!({"content": [{"type": "text", "text": "done"}]})
        }
    }

    fn ask(f: &mut Fake, msg: Value) -> Option<Value> {
        handle(&msg.to_string(), f, Path::new("/work"))
    }

    #[test]
    fn initialize_negotiates_a_version() {
        let mut f = Fake(vec![]);
        let r = ask(&mut f, json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}})).unwrap();
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(r["result"]["serverInfo"]["name"], "material-studio");
        let r = ask(&mut f, json!({"jsonrpc": "2.0", "id": 2, "method": "initialize", "params": {"protocolVersion": "1999-01-01"}})).unwrap();
        assert_eq!(r["result"]["protocolVersion"], PROTOCOL_VERSIONS[0]);
    }

    #[test]
    fn notifications_get_no_reply_and_unknown_methods_an_error() {
        let mut f = Fake(vec![]);
        assert!(ask(&mut f, json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
        let r = ask(&mut f, json!({"jsonrpc": "2.0", "id": "a", "method": "nope"})).unwrap();
        assert_eq!(r["error"]["code"], -32601);
        assert_eq!(r["id"], "a");
        assert_eq!(handle("{", &mut f, Path::new("/"))
            .unwrap()["error"]["code"], -32700);
    }

    #[test]
    fn tools_are_listed_without_the_app_and_calls_are_forwarded() {
        let mut f = Fake(vec![]);
        let r = ask(&mut f, json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).unwrap();
        assert!(r["result"]["tools"].as_array().unwrap().len() > 10);
        assert!(f.0.is_empty());
        let r = ask(&mut f, json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": "open_document", "arguments": {"path": "examples/a.msgraph"}}})).unwrap();
        assert_eq!(r["result"]["content"][0]["text"], "done");
        assert_eq!(f.0[0].0, "open_document");
        assert_eq!(f.0[0].1["path"], Path::new("/work/examples/a.msgraph").to_string_lossy().as_ref());
        let r = ask(&mut f, json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "rm_rf"}})).unwrap();
        assert_eq!(r["error"]["code"], -32602);
    }

    #[test]
    fn run_answers_line_by_line() {
        let mut f = Fake(vec![]);
        let input = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n";
        let mut out = Vec::new();
        run(input.as_bytes(), &mut out, &mut f, Path::new("/")).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert_eq!(serde_json::from_str::<Value>(text.trim()).unwrap()["result"], json!({}));
    }
}
