//! The MCP server on a local address: Streamable HTTP (`POST /mcp`, JSON answers) on
//! 127.0.0.1 only, while the app runs. Same tools and switches as `hmb --mcp` (see `mcp.rs`).
//!
//! Only this computer can connect (loopback). Requests whose `Host` is not 127.0.0.1/localhost
//! or whose `Origin` is a web page elsewhere are refused, so a web site in the browser cannot
//! reach the server through DNS rebinding.

use std::io::Read;
use std::sync::Arc;
use std::thread::JoinHandle;
use tiny_http::{Header, Method, Response, Server, StatusCode};

const MAX_BODY: u64 = 8 * 1024 * 1024;

pub fn url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/mcp")
}

pub struct HttpServer {
    pub port: u16,
    server: Arc<Server>,
    thread: Option<JoinHandle<()>>,
}

impl HttpServer {
    pub fn start(port: u16) -> Result<Self, String> {
        let server = Server::http(("127.0.0.1", port)).map_err(|e| {
            let s = e.to_string();
            if s.contains("in use") || s.contains("Address already") {
                format!("Port {port} ist schon belegt (läuft hmb zweimal?) – anderen Port wählen.")
            } else {
                format!("Server auf Port {port} nicht gestartet: {s}")
            }
        })?;
        let server = Arc::new(server);
        let s = server.clone();
        let thread = std::thread::Builder::new()
            .name("hmb-mcp-http".into())
            .spawn(move || {
                for req in s.incoming_requests() {
                    serve(req, port);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(HttpServer { port, server, thread: Some(thread) })
    }
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        self.server.unblock();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid header")
}

fn text(status: u16, body: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(body)
        .with_status_code(StatusCode(status))
        .with_header(header("Content-Type", "text/plain; charset=utf-8"))
}

fn json(status: u16, v: &serde_json::Value) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(v.to_string())
        .with_status_code(StatusCode(status))
        .with_header(header("Content-Type", "application/json"))
}

fn get<'a>(req: &'a tiny_http::Request, name: &str) -> Option<&'a str> {
    req.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

fn local_host(h: &str) -> bool {
    let host = h.trim().trim_end_matches('/');
    let host = host.rsplit_once(':').map(|(a, p)| if p.chars().all(|c| c.is_ascii_digit()) { a } else { host }).unwrap_or(host);
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// `Origin` of a browser page somewhere else -> refuse. No `Origin` (assistants) is fine.
fn origin_ok(origin: Option<&str>) -> bool {
    match origin {
        None => true,
        Some(o) => {
            let o = o.trim();
            match o.split_once("://") {
                Some(("http", rest)) | Some(("https", rest)) => local_host(rest.split('/').next().unwrap_or("")),
                _ => true, // e.g. vscode-webview://, null
            }
        }
    }
}

fn serve(mut req: tiny_http::Request, port: u16) {
    let path = req.url().split('?').next().unwrap_or("").to_string();
    if !get(&req, "Host").map(local_host).unwrap_or(false) || !origin_ok(get(&req, "Origin")) {
        let _ = req.respond(text(403, "Nur Anfragen von diesem Rechner (127.0.0.1) sind erlaubt."));
        return;
    }
    let resp = match (req.method(), path.as_str()) {
        (Method::Post, "/mcp") => {
            let mut body = String::new();
            let read = req.as_reader().take(MAX_BODY).read_to_string(&mut body);
            match read.map_err(|e| e.to_string()).and_then(|_| serde_json::from_str::<serde_json::Value>(&body).map_err(|e| e.to_string())) {
                Err(e) => json(
                    400,
                    &serde_json::json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("Parse error: {e}")}}),
                ),
                Ok(msg) => match crate::mcp::handle_value(msg) {
                    Some(v) => json(200, &v),
                    None => text(202, ""),
                },
            }
        }
        // no server-initiated stream and no sessions
        (_, "/mcp") => text(405, "Nur POST (Streamable HTTP, JSON-Antworten).").with_header(header("Allow", "POST")),
        (Method::Get, "/") => text(
            200,
            &format!(
                "hmb – Hugo Microblogger: MCP-Server.\nAdresse für Claude Code, Kiro & Co.: {}\n",
                url(port)
            ),
        ),
        _ => text(404, "Nicht gefunden. Der MCP-Server liegt unter /mcp."),
    };
    let _ = req.respond(resp);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_and_origin_checks() {
        assert!(local_host("127.0.0.1:7341"));
        assert!(local_host("localhost:7341"));
        assert!(local_host("[::1]:7341"));
        assert!(!local_host("evil.example:7341"));
        assert!(origin_ok(None));
        assert!(origin_ok(Some("http://localhost:3000")));
        assert!(!origin_ok(Some("https://evil.example")));
        assert!(origin_ok(Some("vscode-webview://abc")));
    }
}

#[cfg(test)]
mod server_tests {
    use super::*;
    use std::io::Write;

    fn post(port: u16, host: &str, body: &str) -> String {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(
            s,
            "POST /mcp HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    /// Runs only with `HMB_HTTP_TEST=1` (it points HOME at a temporary folder).
    #[test]
    fn answers_on_loopback() {
        if std::env::var("HMB_HTTP_TEST").is_err() {
            return;
        }
        let home = std::env::temp_dir().join(format!("hmb-http-{}", std::process::id()));
        let cfgdir = home.join("Library/Application Support/hmb");
        std::fs::create_dir_all(&cfgdir).unwrap();
        std::fs::write(
            cfgdir.join("config.json"),
            format!(
                r#"{{"active":0,"mcp_enabled":true,"mcp_write":true,"profiles":[{{"title":"T","data_dir":"{}","content_subdir":"content"}}]}}"#,
                home.join("blog").display()
            ),
        )
        .unwrap();
        std::env::set_var("HOME", &home);
        let srv = HttpServer::start(17341).unwrap();
        let init = post(17341, "127.0.0.1:17341", r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#);
        assert!(init.starts_with("HTTP/1.1 200") && init.contains("\"hmb\""), "{init}");
        let note = post(17341, "localhost:17341", r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        assert!(note.starts_with("HTTP/1.1 202"), "{note}");
        let c = post(17341, "127.0.0.1:17341", r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"create_entry","arguments":{"title":"Per HTTP","tags":["web"]}}}"#);
        assert!(c.contains("per-http") && c.contains("\"isError\":false"), "{c}");
        let l = post(17341, "127.0.0.1:17341", r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_entries","arguments":{"tags":["web"]}}}"#);
        assert!(l.contains("Per HTTP"), "{l}");
        let evil = post(17341, "evil.example:17341", r#"{"jsonrpc":"2.0","id":4,"method":"ping"}"#);
        assert!(evil.starts_with("HTTP/1.1 403"), "{evil}");
        drop(srv);
        assert!(std::net::TcpStream::connect(("127.0.0.1", 17341)).is_err(), "port must be free after stop");
        let _ = std::fs::remove_dir_all(&home);
    }
}
