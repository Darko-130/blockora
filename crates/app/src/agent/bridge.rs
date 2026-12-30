//! `blockora --mcp`: spricht MCP über stdin/stdout und reicht Werkzeugaufrufe
//! an die laufende App weiter. Startet selbst kein Fenster.

use super::{Answer, socket_dir};
use serde_json::{Value, json};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// Unterstützte Protokollversionen, neueste zuerst.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Blockora builds graybox (blockout) worlds for games. You work in the world the user has \
open and they see every change at once. 1 unit = 1 metre, Y is up, +X is right and +Z is towards the viewer; -Z is the \
front. The world is centred on the origin, so a 1024 m world reaches from -512 to 512. The test character is 1.80 m \
tall, walks up slopes to 50 degrees and steps to 0.2 m. Call get_world first, shape the terrain before placing \
elements, and check the result with screenshot.";

pub fn tools() -> Value {
    serde_json::from_str(include_str!("tools.json")).unwrap_or_default()
}

pub fn run() -> io::Result<()> {
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = handle(&line, call_app) {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Beantwortet eine Zeile. Mitteilungen ohne `id` bekommen keine Antwort.
fn handle(line: &str, call: impl Fn(&str, &Value) -> Answer) -> Option<Value> {
    let Ok(msg) = serde_json::from_str::<Value>(line) else {
        return Some(error(Value::Null, -32700, "Parse error"));
    };
    let id = msg.get("id")?.clone();
    let Some(method) = msg["method"].as_str() else {
        // Antworten des Clients erwarten wir nicht, sie sind aber kein Fehler.
        let answer = msg.get("result").is_some() || msg.get("error").is_some();
        return (!answer).then(|| error(id, -32600, "Invalid request"));
    };
    let params = &msg["params"];
    let result = match method {
        "initialize" => {
            let wanted = params["protocolVersion"].as_str().unwrap_or_default();
            json!({
                "protocolVersion": VERSIONS.iter().find(|v| **v == wanted).unwrap_or(&VERSIONS[0]),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "blockora", "title": "Blockora", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            if !tools().as_array().is_some_and(|t| t.iter().any(|t| t["name"] == name)) {
                return Some(error(id, -32602, &format!("Unknown tool: {name}")));
            }
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let (content, failed) = match call(name, &args) {
                Answer::Ok(v) => (json!({ "type": "text", "text": v.to_string() }), false),
                Answer::Image(data) => (json!({ "type": "image", "data": data, "mimeType": "image/png" }), false),
                Answer::Error(e) => (json!({ "type": "text", "text": e }), true),
            };
            json!({ "content": [content], "isError": failed })
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// Verbindet mit dem zuletzt freigegebenen Blockora-Fenster.
fn connect() -> Option<UnixStream> {
    let mut found: Vec<_> = std::fs::read_dir(socket_dir())
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "sock"))
        .map(|p| (p.metadata().and_then(|m| m.modified()).ok(), p))
        .collect();
    found.sort();
    found.into_iter().rev().find_map(|(_, p)| UnixStream::connect(p).ok())
}

fn call_app(name: &str, args: &Value) -> Answer {
    let Some(stream) = connect() else {
        return Answer::Error(
            "No Blockora window accepts agents. Ask the user to open Blockora and switch on \
             File > Connect AI agent (Datei > KI-Agent verbinden)."
                .into(),
        );
    };
    let talk = || -> io::Result<Answer> {
        stream.set_read_timeout(Some(Duration::from_secs(150)))?;
        writeln!(&stream, "{}", json!({ "tool": name, "arguments": args }))?;
        let mut line = String::new();
        BufReader::new(&stream).take(64 << 20).read_line(&mut line)?;
        serde_json::from_str(&line).map_err(io::Error::other)
    };
    talk().unwrap_or_else(|_| Answer::Error("The connection to Blockora was interrupted.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(msg: Value) -> Option<Value> {
        handle(&msg.to_string(), |name, _| match name {
            "undo" => Answer::Error("nein".into()),
            _ => Answer::Ok(json!({ "ok": true })),
        })
    }

    #[test]
    fn handshake_and_tools() {
        let init = |v: &str| {
            let r =
                ask(json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": v } }));
            r.expect("Antwort")["result"]["protocolVersion"].clone()
        };
        assert_eq!(init("2025-03-26"), "2025-03-26");
        assert_eq!(init("1999-01-01"), VERSIONS[0]);
        assert!(ask(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        let list = ask(json!({ "id": "a", "method": "tools/list" })).expect("Antwort");
        assert_eq!(list["id"], "a");
        assert!(list["result"]["tools"].as_array().is_some_and(|t| t.len() > 10));
    }

    #[test]
    fn errors_follow_the_protocol() {
        let code = |r: Option<Value>| r.expect("Antwort")["error"]["code"].clone();
        assert_eq!(code(handle("{kaputt", |_, _| Answer::Ok(Value::Null))), -32700);
        assert_eq!(code(ask(json!({ "id": 1, "method": "gibtsnicht" }))), -32601);
        assert_eq!(code(ask(json!({ "id": 1, "method": "tools/call", "params": { "name": "x" } }))), -32602);
        assert_eq!(code(ask(json!({ "id": 1 }))), -32600);
        let failed = ask(json!({ "id": 1, "method": "tools/call", "params": { "name": "undo" } })).expect("Antwort");
        assert_eq!(failed["result"]["isError"], true);
    }
}
