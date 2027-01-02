//! Carries tool calls from the Claude CLI to the running app.
//!
//! The CLI starts `sali.exe --mcp` and speaks MCP with it over stdin/stdout. That helper
//! holds no power of its own: it passes each call to the app over a local connection
//! protected by a random token, and the app decides.

use crate::tools::{self, Tools};
use serde_json::{Value, json};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::Duration;

pub const PORT_ENV: &str = "SALI_PORT";
pub const TOKEN_ENV: &str = "SALI_TOKEN";
const MAX_MESSAGE: u64 = 64 * 1024;

#[derive(Clone)]
pub struct Bridge {
    pub port: u16,
    pub token: String,
}

/// Start answering tool calls inside the app.
pub fn start(tools: Tools) -> anyhow::Result<Bridge> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|e| anyhow::anyhow!("no random numbers: {e}"))?;
    let token: String = secret.iter().map(|b| format!("{b:02x}")).collect();
    let bridge = Bridge {
        port: listener.local_addr()?.port(),
        token: token.clone(),
    };
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (tools, token) = (tools.clone(), token.clone());
            std::thread::spawn(move || serve(stream, &tools, &token));
        }
    });
    Ok(bridge)
}

fn serve(mut stream: TcpStream, tools: &Tools, token: &str) -> Option<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut line = String::new();
    BufReader::new((&stream).take(MAX_MESSAGE))
        .read_line(&mut line)
        .ok()?;
    let request: Value = serde_json::from_str(&line).ok()?;
    if request["token"].as_str() != Some(token) {
        return None;
    }
    let reply = match tools.call(request["tool"].as_str()?, &request["args"]) {
        Ok(text) => json!({"text": text, "failed": false}),
        Err(text) => json!({"text": text, "failed": true}),
    };
    writeln!(stream, "{reply}").ok()
}

fn forward(tool: &str, args: &Value) -> anyhow::Result<Value> {
    let port: u16 = std::env::var(PORT_ENV)?.parse()?;
    let token = std::env::var(TOKEN_ENV)?;
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    writeln!(
        stream,
        "{}",
        json!({"token": token, "tool": tool, "args": args})
    )?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    Ok(serde_json::from_str(&line)?)
}

/// The `sali.exe --mcp` helper: one JSON-RPC message per line until stdin closes.
pub fn run_mcp() -> io::Result<()> {
    let mut out = io::stdout();
    for line in io::stdin().lines() {
        let Ok(message) = serde_json::from_str::<Value>(&line?) else {
            continue;
        };
        if let Some(reply) = respond(&message, forward) {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

fn respond(message: &Value, call: impl Fn(&str, &Value) -> anyhow::Result<Value>) -> Option<Value> {
    let id = message.get("id")?; // notifications need no reply
    let params = &message["params"];
    let result = match message["method"].as_str()? {
        "initialize" => json!({
            "protocolVersion": params["protocolVersion"],
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "sali", "version": env!("CARGO_PKG_VERSION")},
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools::definitions()}),
        "tools/call" => {
            let reply = call(
                params["name"].as_str().unwrap_or_default(),
                &params["arguments"],
            )
            .unwrap_or_else(|_| json!({"text": "Sali is not running.", "failed": true}));
            let text = reply["text"].as_str().unwrap_or_default();
            let content = match text.strip_prefix(tools::PICTURE) {
                Some(data) if params["name"] == tools::LOOK => {
                    json!({"type": "image", "data": data, "mimeType": "image/jpeg"})
                }
                _ => json!({"type": "text", "text": text}),
            };
            json!({"content": [content], "isError": reply["failed"]})
        }
        _ => {
            return Some(json!({"jsonrpc": "2.0", "id": id,
                "error": {"code": -32601, "message": "Method not found"}}));
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn ask(bridge: &Bridge, token: &str) -> String {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, bridge.port)).unwrap();
        writeln!(s, "{}", json!({"token": token, "tool": "nope", "args": {}})).unwrap();
        let mut reply = String::new();
        let _ = s.read_to_string(&mut reply);
        reply
    }

    #[test]
    fn calls_without_the_token_get_nothing() {
        let bridge = start(Tools {
            monitor: Default::default(),
            approvals: Default::default(),
            act: Default::default(),
            jobs: Default::default(),
            wake: Arc::new(|| ()),
        })
        .unwrap();
        assert_eq!(ask(&bridge, "wrong"), "");
        assert!(ask(&bridge, &bridge.token).contains("Unknown tool"));
    }

    #[test]
    fn speaks_mcp() {
        let call = |tool: &str, _: &Value| Ok(json!({"text": tool, "failed": false}));
        let list = respond(&json!({"id": 1, "method": "tools/list"}), call).unwrap();
        let names: Vec<_> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(names[..names.len() - 1], tools::NAMES);
        assert_eq!(names.last().unwrap(), tools::LOOK);
        let message = json!({"id": 2, "method": "tools/call", "params": {"name": "x"}});
        assert_eq!(
            respond(&message, call).unwrap()["result"]["content"][0]["text"],
            "x"
        );
        let picture = |_: &str, _: &Value| {
            Ok(json!({"text": format!("{}QUJD", tools::PICTURE), "failed": false}))
        };
        let seen = |name| {
            let ask = json!({"id": 4, "method": "tools/call", "params": {"name": name}});
            respond(&ask, picture).unwrap()["result"]["content"][0]["type"].clone()
        };
        assert_eq!(
            (seen(tools::LOOK), seen("list_apps")),
            (json!("image"), json!("text"))
        );
        assert!(respond(&json!({"method": "notifications/initialized"}), call).is_none());
        assert!(respond(&json!({"id": 3, "method": "other"}), call).unwrap()["error"].is_object());
    }
}
