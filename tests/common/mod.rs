//! Spawned servers run isolated (temp dir as cwd, `HOME` and `XDG_CONFIG_HOME`)
//! so no real `.env` or config.json leaks in. `TZ` is `America/Chicago`.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use httpmock::MockServer;
use serde_json::{Value, json};

pub const ACCESS_TOKEN: &str = "test-access-token";
pub const SESSION_TOKEN: &str = "test-session-token";
/// A 24-char hex project ID: resolved without a `GET /project` lookup.
pub const HEX_PROJECT: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";

pub const V1: &str = "/open/v1";
pub const V2: &str = "/api/v2";

const TIMEOUT: Duration = Duration::from_secs(30);

pub fn v1(path: &str) -> String {
    format!("{V1}{path}")
}

pub fn v2(path: &str) -> String {
    format!("{V2}{path}")
}

pub fn start(server: &MockServer) -> McpClient {
    McpBuilder::new(server).start()
}

pub fn mock_projects(server: &MockServer, projects: Value) -> httpmock::Mock<'_> {
    server.mock(|when, then| {
        when.method(httpmock::Method::GET)
            .path(v1("/project"))
            .header("Authorization", format!("Bearer {ACCESS_TOKEN}"));
        then.status(200).json_body(projects);
    })
}

pub fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ticktick-cli")
}

pub fn isolated_command(dir: &Path) -> Command {
    let mut cmd = Command::new(bin());
    cmd.current_dir(dir)
        .env("HOME", dir)
        .env("XDG_CONFIG_HOME", dir)
        .env("TZ", "America/Chicago");
    for var in [
        "TICKTICK_ACCESS_TOKEN",
        "TICKTICK_REFRESH_TOKEN",
        "TICKTICK_V2_SESSION_TOKEN",
        "TICKTICK_CLIENT_ID",
        "TICKTICK_CLIENT_SECRET",
        "TICKTICK_API_BASE",
        "TICKTICK_V2_BASE",
        "TICKTICK_MS_BASE",
        "TICKTICK_OAUTH_TOKEN_URL",
        "TICKTICK_HTTP_TIMEOUT_SECS",
        "TICKTICK_TIMEZONE",
        "TICKTICK_MCP_TRANSPORT",
        "TICKTICK_MCP_HOST",
        "TICKTICK_MCP_PORT",
        "FASTMCP_HTTP_ALLOWED_HOSTS",
        "FASTMCP_HTTP_ALLOWED_ORIGINS",
    ] {
        cmd.env_remove(var);
    }
    cmd
}

pub fn write_config(dir: &Path, config: &Value) {
    let cfg_dir = dir.join("ticktick-cli");
    std::fs::create_dir_all(&cfg_dir).unwrap();
    std::fs::write(cfg_dir.join("config.json"), config.to_string()).unwrap();
}

pub struct McpBuilder {
    extended: bool,
    dir: tempfile::TempDir,
    envs: Vec<(String, String)>,
}

impl McpBuilder {
    pub fn new(server: &MockServer) -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            extended: false,
            envs: vec![
                ("TICKTICK_ACCESS_TOKEN".into(), ACCESS_TOKEN.into()),
                ("TICKTICK_V2_SESSION_TOKEN".into(), SESSION_TOKEN.into()),
                ("TICKTICK_API_BASE".into(), server.url("/open/v1")),
                ("TICKTICK_V2_BASE".into(), server.url("/api/v2")),
                ("TICKTICK_MS_BASE".into(), server.url("/ms")),
            ],
        }
    }

    pub fn extended(mut self) -> Self {
        self.extended = true;
        self
    }

    pub fn env(mut self, key: &str, value: &str) -> Self {
        self.envs.retain(|(k, _)| k != key);
        self.envs.push((key.into(), value.into()));
        self
    }

    pub fn config(self, config: Value) -> Self {
        write_config(self.dir.path(), &config);
        self
    }

    pub fn start(self) -> McpClient {
        let mut client = self.spawn();
        client.initialize();
        client
    }

    pub fn spawn(self) -> McpClient {
        let mut cmd = isolated_command(self.dir.path());
        cmd.arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if self.extended {
            cmd.arg("--extended");
        }
        for (k, v) in &self.envs {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("spawn ticktick-cli mcp");
        let stdin = child.stdin.take().unwrap();
        let lines = read_lines(child.stdout.take().unwrap());
        drain(child.stderr.take().unwrap());
        McpClient {
            child,
            stdin: Some(stdin),
            lines,
            next_id: 1,
            _dir: self.dir,
        }
    }
}

/// Lines from `pipe`. It is drained for the child's lifetime, even after the
/// receiver is dropped, so the child never blocks on a full pipe or gets EPIPE.
pub fn read_lines(pipe: impl Read + Send + 'static) -> Receiver<String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(pipe).split(b'\n') {
            let Ok(line) = line else { break };
            let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
        }
    });
    rx
}

fn drain(pipe: impl Read + Send + 'static) {
    drop(read_lines(pipe));
}

pub fn first_line(pipe: impl Read + Send + 'static) -> String {
    read_lines(pipe)
        .recv_timeout(TIMEOUT)
        .expect("no line before the timeout")
}

#[derive(Debug)]
pub struct ToolCall {
    pub is_error: bool,
    pub text: String,
}

impl ToolCall {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.text)
            .unwrap_or_else(|e| panic!("tool output is not JSON ({e}): {}", self.text))
    }

    pub fn ok(self) -> Self {
        assert!(!self.is_error, "tool call failed: {}", self.text);
        self
    }
}

pub struct McpClient {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    next_id: u64,
    _dir: tempfile::TempDir,
}

impl McpClient {
    pub fn send(&mut self, msg: &Value) {
        let stdin = self.stdin.as_mut().expect("stdin open");
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
    }

    /// Every stdout line must be JSON-RPC.
    pub fn recv(&mut self) -> Value {
        let line = self
            .lines
            .recv_timeout(TIMEOUT)
            .expect("timed out waiting for the MCP server");
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("non-JSON on stdout ({e}): {line}"))
    }

    pub fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let msg = self.recv();
            if msg.get("id") == Some(&json!(id)) {
                return msg;
            }
        }
    }

    pub fn result(&mut self, method: &str, params: Value) -> Value {
        let resp = self.request(method, params);
        assert!(resp.get("error").is_none(), "{method} failed: {resp}");
        resp["result"].clone()
    }

    pub fn initialize(&mut self) -> Value {
        let result = self.result(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "ticktick-cli-tests", "version": "0"}
            }),
        );
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        result
    }

    pub fn list_tools(&mut self) -> Vec<Value> {
        let result = self.result("tools/list", json!({}));
        result["tools"].as_array().unwrap().clone()
    }

    pub fn call_tool(&mut self, name: &str, args: Value) -> ToolCall {
        let result = self.result("tools/call", json!({"name": name, "arguments": args}));
        let text = result["content"]
            .as_array()
            .map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|b| b["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_default();
        let is_error = result["isError"].as_bool().unwrap_or(false);
        check_structured(name, is_error, &text, &result["structuredContent"]);
        ToolCall { is_error, text }
    }

    pub fn list_resources(&mut self) -> Vec<Value> {
        let result = self.result("resources/list", json!({}));
        result["resources"].as_array().unwrap().clone()
    }

    pub fn read_resource(&mut self, uri: &str) -> Value {
        let result = self.result("resources/read", json!({"uri": uri}));
        let text = result["contents"][0]["text"].as_str().unwrap();
        serde_json::from_str(text).unwrap()
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct HttpServer {
    child: Child,
    pub port: u16,
    _dir: tempfile::TempDir,
}

impl HttpServer {
    pub fn start(args: &[&str], envs: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut cmd = isolated_command(dir.path());
        cmd.args(["mcp", "--http", "--port", "0"])
            .args(args)
            .env("TICKTICK_ACCESS_TOKEN", ACCESS_TOKEN)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("spawn ticktick-cli mcp --http");
        let rx = read_lines(child.stderr.take().unwrap());
        let port = loop {
            let line = rx
                .recv_timeout(TIMEOUT)
                .expect("HTTP server did not report its address");
            if let Some(rest) = line.split("http://127.0.0.1:").nth(1) {
                break rest.trim_end_matches("/mcp").parse().unwrap();
            }
        };
        Self {
            child,
            port,
            _dir: dir,
        }
    }

    pub fn host(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    /// Initializes a session and returns its id.
    pub fn session(&self) -> String {
        let init = http_post(self.port, &self.host(), None, &initialize_request(1));
        assert_eq!(init.status, 200, "{init:?}");
        let session = init.header("mcp-session-id").unwrap().to_string();
        let ack = http_post(
            self.port,
            &self.host(),
            Some(&session),
            &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        );
        assert_eq!(ack.status, 202, "{ack:?}");
        session
    }

    /// Opens the session's standalone SSE stream and returns once its headers arrive.
    pub fn open_sse(&self, session: &str) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        let req = format!(
            "GET /mcp HTTP/1.1\r\nHost: {}\r\nAccept: text/event-stream\r\n\
             MCP-Protocol-Version: 2025-06-18\r\nMcp-Session-Id: {session}\r\n\r\n",
            self.host()
        );
        stream.write_all(req.as_bytes()).unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            assert_eq!(stream.read(&mut byte).unwrap(), 1, "SSE stream closed");
            head.push(byte[0]);
        }
        let head = String::from_utf8_lossy(&head);
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        stream
    }

    pub fn signal(&self, sig: i32) {
        assert_eq!(unsafe { libc::kill(self.child.id() as i32, sig) }, 0);
    }

    /// The exit status, if the process exits within `within`.
    pub fn wait_exit(&mut self, within: Duration) -> Option<std::process::ExitStatus> {
        let start = std::time::Instant::now();
        while start.elapsed() < within {
            if let Some(status) = self.child.try_wait().unwrap() {
                return Some(status);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    }
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn initialize_request(id: u64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "ticktick-cli-tests", "version": "0"}
        }
    })
}

#[derive(Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl HttpResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn json(&self) -> Value {
        if let Ok(v) = serde_json::from_str(&self.body) {
            return v;
        }
        self.body
            .lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .filter_map(|d| serde_json::from_str(d.trim()).ok())
            .next()
            .unwrap_or_else(|| panic!("no JSON in response body: {}", self.body))
    }
}

/// Raw socket so the `Host` header can be anything.
pub fn http_post(
    port: u16,
    host_header: &str,
    session: Option<&str>,
    body: &Value,
) -> HttpResponse {
    http_post_with(port, host_header, session, &[], body)
}

pub fn http_post_with(
    port: u16,
    host_header: &str,
    session: Option<&str>,
    extra_headers: &[(&str, &str)],
    body: &Value,
) -> HttpResponse {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    let body = body.to_string();
    let mut req = format!(
        "POST /mcp HTTP/1.1\r\nHost: {host_header}\r\nContent-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\nContent-Length: {}\r\n\
         MCP-Protocol-Version: 2025-06-18\r\nConnection: close\r\n",
        body.len()
    );
    if let Some(s) = session {
        req.push_str(&format!("Mcp-Session-Id: {s}\r\n"));
    }
    for (k, v) in extra_headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(&body);
    stream.write_all(req.as_bytes()).unwrap();

    // SSE streams may stay open, so also stop at a complete response event.
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&raw);
                if text.contains("\"jsonrpc\"") && text.contains("\n\n") && sse_done(&text) {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    parse_http(&String::from_utf8_lossy(&raw))
}

fn sse_done(text: &str) -> bool {
    text.lines().any(|l| {
        l.strip_prefix("data:")
            .and_then(|d| serde_json::from_str::<Value>(d.trim()).ok())
            .is_some_and(|v| v.get("result").is_some() || v.get("error").is_some())
    })
}

fn parse_http(raw: &str) -> HttpResponse {
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((raw, ""));
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or_default();
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    let chunked = headers.iter().any(|(k, v)| {
        k.eq_ignore_ascii_case("transfer-encoding") && v.eq_ignore_ascii_case("chunked")
    });
    let body = if chunked {
        dechunk(body)
    } else {
        body.to_string()
    };
    HttpResponse {
        status,
        headers,
        body,
    }
}

fn dechunk(mut body: &str) -> String {
    let mut out = String::new();
    while let Some((size, rest)) = body.split_once("\r\n") {
        let Ok(n) = usize::from_str_radix(size.trim(), 16) else {
            break;
        };
        if n == 0 {
            break;
        }
        let n = n.min(rest.len());
        out.push_str(&rest[..n]);
        body = rest[n..].strip_prefix("\r\n").unwrap_or(&rest[n..]);
    }
    out
}

/// FastMCP's output schemas, as the server declares them.
pub fn output_schemas() -> serde_json::Map<String, Value> {
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/mcp/output_schemas.json"
    ))
    .unwrap();
    serde_json::from_str(&raw).unwrap()
}

/// Every successful call of a tool with an output schema carries the
/// `structuredContent` FastMCP would send; other calls carry none.
fn check_structured(name: &str, is_error: bool, text: &str, structured: &Value) {
    let schemas = output_schemas();
    let Some(schema) = schemas.get(name).filter(|_| !is_error) else {
        assert!(
            structured.is_null(),
            "{name}: unexpected structuredContent {structured}"
        );
        return;
    };
    let expected = if schema["x-fastmcp-wrap-result"] == true {
        if schema["properties"]["result"]["type"] == "string" {
            json!({"result": text})
        } else {
            let v: Value = serde_json::from_str(text).unwrap();
            assert!(v.is_array(), "{name}: expected a list, got {text}");
            json!({"result": v})
        }
    } else {
        let v: Value = serde_json::from_str(text).unwrap();
        assert!(v.is_object(), "{name}: expected an object, got {text}");
        v
    };
    assert_eq!(structured, &expected, "{name}: structuredContent");
}
