//! LiteMD 局域网传书：仅由 Android 壳启用，不依赖任何 Web 框架。
//!
//! 电脑浏览器打开 `url()` 即可拖入 Markdown 文件；文件写入 `inbox` 目录。

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// 单次上传上限：10 MiB。
pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 16 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub enum TransferError {
    Io(io::Error),
    AlreadyStarted,
    BadRequest(String),
    PayloadTooLarge,
}

impl std::fmt::Display for TransferError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransferError::Io(error) => write!(f, "transfer io error: {error}"),
            TransferError::AlreadyStarted => write!(f, "transfer server is already started"),
            TransferError::BadRequest(message) => write!(f, "transfer bad request: {message}"),
            TransferError::PayloadTooLarge => write!(f, "transfer payload too large"),
        }
    }
}

impl std::error::Error for TransferError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            TransferError::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for TransferError {
    fn from(error: io::Error) -> Self {
        TransferError::Io(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceivedFile {
    pub name: String,
    pub size: usize,
    pub path: String,
}

struct State {
    stop: AtomicBool,
    received: Mutex<Vec<ReceivedFile>>,
}

/// 正在运行的局域网传书服务；`Drop` 会停止接受连接。
pub struct TransferServer {
    addr: SocketAddr,
    inbox_dir: PathBuf,
    state: Arc<State>,
    thread: Option<JoinHandle<()>>,
}

impl TransferServer {
    /// 绑定 `0.0.0.0:port`（0 表示随机可用端口），并在后台线程处理请求。
    pub fn start(inbox_dir: impl Into<PathBuf>, port: u16) -> Result<Self, TransferError> {
        let inbox_dir = inbox_dir.into();
        fs::create_dir_all(&inbox_dir)?;
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let state = Arc::new(State {
            stop: AtomicBool::new(false),
            received: Mutex::new(Vec::new()),
        });
        let thread_state = Arc::clone(&state);
        let thread_dir = inbox_dir.clone();
        let thread = thread::spawn(move || accept_loop(listener, thread_state, thread_dir));
        Ok(Self {
            addr,
            inbox_dir,
            state,
            thread: Some(thread),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn inbox_dir(&self) -> &Path {
        &self.inbox_dir
    }

    /// 供手机展示给电脑访问的地址（优先局域网 IPv4，失败回退 127.0.0.1）。
    pub fn url(&self) -> String {
        let host = local_ipv4().unwrap_or(Ipv4Addr::LOCALHOST);
        format!("http://{host}:{}", self.addr.port())
    }

    pub fn received(&self) -> Vec<ReceivedFile> {
        self.state
            .received
            .lock()
            .map(|files| files.clone())
            .unwrap_or_default()
    }

    pub fn shutdown(&mut self) {
        self.state.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for TransferServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn accept_loop(listener: TcpListener, state: Arc<State>, inbox_dir: PathBuf) {
    while !state.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _peer)) => {
                let _ = handle_connection(stream, &state, &inbox_dir);
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(15));
            }
            Err(_) => break,
        }
    }
}

struct Response {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
}

impl Response {
    fn new(status: u16, content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            content_type,
            body: body.into(),
        }
    }

    fn json<T: Serialize>(status: u16, value: &T) -> Self {
        match serde_json::to_vec(value) {
            Ok(body) => Self::new(status, "application/json; charset=utf-8", body),
            Err(error) => Self::new(
                500,
                "application/json; charset=utf-8",
                format!(r#"{{"ok":false,"error":"{}"}}"#, error),
            ),
        }
    }

    fn text(status: u16, body: impl Into<String>) -> Self {
        Self::new(status, "text/plain; charset=utf-8", body.into())
    }
}

fn handle_connection(stream: TcpStream, state: &State, inbox_dir: &Path) -> io::Result<()> {
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
    let mut reader = BufReader::new(stream);
    let response = process_request(&mut reader, state, inbox_dir);
    let stream = reader.get_mut();
    respond(stream, response)
}

fn process_request(reader: &mut BufReader<TcpStream>, state: &State, inbox_dir: &Path) -> Response {
    let mut request_line = String::new();
    match reader.read_line(&mut request_line) {
        Ok(0) => return Response::text(400, "empty request"),
        Ok(_) => {}
        Err(error) => return Response::text(400, format!("bad request: {error}")),
    }
    let mut parts = request_line.split_whitespace();
    let Some(method) = parts.next() else {
        return Response::text(400, "missing method");
    };
    let Some(target) = parts.next() else {
        return Response::text(400, "missing target");
    };
    let Some(version) = parts.next() else {
        return Response::text(400, "missing http version");
    };
    if !version.starts_with("HTTP/") {
        return Response::text(400, "invalid http version");
    }
    let mut header_bytes = request_line.len();
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                header_bytes += line.len();
                if header_bytes > MAX_HEADER_BYTES {
                    return Response::text(431, "headers too large");
                }
                if line == "\r\n" || line == "\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':') {
                    if name.eq_ignore_ascii_case("content-length") {
                        match value.trim().parse::<usize>() {
                            Ok(length) => content_length = Some(length),
                            Err(_) => return Response::text(400, "invalid content-length"),
                        }
                    }
                }
            }
            Err(error) => return Response::text(400, format!("bad headers: {error}")),
        }
    }

    let (path, query) = target
        .split_once('?')
        .map_or((target, ""), |(path, query)| (path, query));

    match (method, path) {
        ("GET", "/") => Response::new(200, "text/html; charset=utf-8", UPLOAD_PAGE.as_bytes()),
        ("GET", "/health") => Response::text(200, "ok"),
        ("GET", "/api/files") => {
            let files = state
                .received
                .lock()
                .map(|files| files.clone())
                .unwrap_or_default();
            Response::json(200, &serde_json::json!({ "files": files }))
        }
        ("POST", "/upload") => {
            let Some(raw_name) = query_param(query, "name") else {
                return Response::text(400, "missing name query parameter");
            };
            let name = match decode_percent(raw_name) {
                Ok(name) => name,
                Err(message) => return Response::text(400, message),
            };
            if let Err(message) = validate_file_name(&name) {
                return Response::text(400, message);
            }
            let Some(length) = content_length else {
                return Response::text(411, "content-length required");
            };
            if length > MAX_UPLOAD_BYTES {
                return Response::text(413, "file too large");
            }
            let mut body = Vec::with_capacity(length.min(64 * 1024));
            if let Err(error) = reader.by_ref().take(length as u64).read_to_end(&mut body) {
                return Response::text(400, format!("failed to read body: {error}"));
            }
            if body.len() != length {
                return Response::text(400, "incomplete body");
            }
            match save_upload(inbox_dir, &name, &body) {
                Ok(file) => {
                    if let Ok(mut received) = state.received.lock() {
                        received.push(file.clone());
                    }
                    Response::json(200, &serde_json::json!({ "ok": true, "file": file }))
                }
                Err(error) => Response::text(500, format!("failed to save file: {error}")),
            }
        }
        _ => Response::text(404, "not found"),
    }
}

fn respond(stream: &mut TcpStream, response: Response) -> io::Result<()> {
    let reason = match response.status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        411 => "Length Required",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        _ => "Response",
    };
    let head = format!(
        "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        response.status,
        response.content_type,
        response.body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}

fn validate_file_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("empty file name".to_string());
    }
    if name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\0')
    {
        return Err("invalid file name".to_string());
    }
    let extension = Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("");
    if !(extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")) {
        return Err("only .md and .markdown files are accepted".to_string());
    }
    Ok(())
}

fn save_upload(inbox_dir: &Path, name: &str, body: &[u8]) -> io::Result<ReceivedFile> {
    fs::create_dir_all(inbox_dir)?;
    let target = unique_target(inbox_dir, name);
    let file_name = target
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(name)
        .to_string();
    let temp = inbox_dir.join(format!(
        ".upload-{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    {
        let mut file = fs::File::create(&temp)?;
        file.write_all(body)?;
        file.sync_all()?;
    }
    if let Err(error) = fs::rename(&temp, &target) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    Ok(ReceivedFile {
        name: file_name,
        size: body.len(),
        path: target.to_string_lossy().to_string(),
    })
}

fn unique_target(inbox_dir: &Path, name: &str) -> PathBuf {
    let candidate = inbox_dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("file");
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("md");
    for index in 1..1000 {
        let next = inbox_dir.join(format!("{stem} ({index}).{extension}"));
        if !next.exists() {
            return next;
        }
    }
    inbox_dir.join(format!("{stem}-{}.{extension}", std::process::id()))
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        (name == key).then_some(value)
    })
}

fn decode_percent(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                if index + 2 >= bytes.len() {
                    return Err("incomplete percent escape".to_string());
                }
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3])
                    .map_err(|_| "invalid percent escape".to_string())?;
                let value = u8::from_str_radix(hex, 16)
                    .map_err(|_| "invalid percent escape".to_string())?;
                output.push(value);
                index += 3;
            }
            byte => {
                output.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(output).map_err(|_| "file name must be valid utf-8".to_string())
}

fn local_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(8, 8, 8, 8), 80)).ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

const UPLOAD_PAGE: &str = r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>LiteMD 传书</title>
<style>
body{font-family:system-ui,sans-serif;margin:0;padding:24px;background:#f6f7f9;color:#1c1f24}
main{max-width:560px;margin:0 auto;background:#fff;border-radius:12px;padding:24px;box-shadow:0 2px 12px rgba(0,0,0,.06)}
.drop{border:2px dashed #9aa4b2;border-radius:10px;padding:32px 16px;text-align:center;margin-bottom:16px}
input[type=file]{margin-top:8px}
button{background:#2563eb;color:#fff;border:0;border-radius:8px;padding:10px 18px;font-size:15px;cursor:pointer}
pre{white-space:pre-wrap;background:#f1f3f5;border-radius:8px;padding:12px;min-height:40px}
</style>
</head>
<body><main>
<h1>LiteMD 局域网传书</h1>
<div class="drop" id="drop">
<p>把 .md / .markdown 文件拖到此处，或点击选择文件</p>
<input id="file" type="file" accept=".md,.markdown" multiple>
</div>
<button id="send">上传</button>
<pre id="out">等待上传…</pre>
</main>
<script>
const out = document.getElementById('out');
const input = document.getElementById('file');
const drop = document.getElementById('drop');
let files = [];
function report(text){ out.textContent = text; }
function addFiles(list){ files = Array.from(list); if(files.length){ report('已选择：' + files.map(f=>f.name).join('、')); } }
input.addEventListener('change', ()=>addFiles(input.files));
drop.addEventListener('dragover', e=>{ e.preventDefault(); drop.style.background='#eef2ff'; });
drop.addEventListener('dragleave', ()=>{ drop.style.background=''; });
drop.addEventListener('drop', e=>{ e.preventDefault(); drop.style.background=''; addFiles(e.dataTransfer.files); });
document.getElementById('send').addEventListener('click', async ()=>{
  if(!files.length){ report('请先选择 .md 文件'); return; }
  for(const file of files){
    if(!/\.(md|markdown)$/i.test(file.name)){ report('跳过非 Markdown 文件：'+file.name); continue; }
    report('上传中：'+file.name);
    const response = await fetch('/upload?name='+encodeURIComponent(file.name), { method:'POST', headers:{'Content-Type':'application/octet-stream'}, body:file });
    const data = await response.json().catch(()=>({ok:false,error:'响应解析失败'}));
    if(!response.ok || !data.ok){ report('上传失败：'+(data.error||response.status)); return; }
    report('上传成功：'+data.file.name+'（'+data.file.size+' 字节）');
  }
});
</script>
</body></html>
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream as ClientStream;

    fn raw_request(addr: SocketAddr, request: &[u8]) -> String {
        let mut stream = ClientStream::connect(addr).unwrap();
        stream.write_all(request).unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    #[test]
    fn serves_health_page_and_rejects_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let server = TransferServer::start(dir.path(), 0).unwrap();
        let addr = server.local_addr();

        let health = raw_request(addr, b"GET /health HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(health.starts_with("HTTP/1.1 200 OK"));
        assert!(health.ends_with("\r\n\r\nok"));

        let page = raw_request(addr, b"GET / HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(page.contains("LiteMD 局域网传书"));
        assert!(page.contains("/upload?name="));

        let bad = raw_request(
            addr,
            b"POST /upload?name=..%2Fevil.md HTTP/1.1\r\nHost: x\r\nContent-Length: 1\r\n\r\na",
        );
        assert!(bad.starts_with("HTTP/1.1 400 Bad Request"));
        assert!(!dir.path().join("evil.md").exists());

        let wrong_extension = raw_request(
            addr,
            b"POST /upload?name=evil.txt HTTP/1.1\r\nHost: x\r\nContent-Length: 1\r\n\r\na",
        );
        assert!(wrong_extension.starts_with("HTTP/1.1 400 Bad Request"));
    }

    #[test]
    fn uploads_markdown_and_reports_received_files() {
        let dir = tempfile::tempdir().unwrap();
        let server = TransferServer::start(dir.path(), 0).unwrap();
        let addr = server.local_addr();

        let mut request =
            b"POST /upload?name=note.md HTTP/1.1\r\nHost: x\r\nContent-Length: 11\r\n\r\n".to_vec();
        request.extend_from_slice(b"# Hello md\n");
        let response = raw_request(addr, &request);
        assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
        assert!(response.contains(r#""ok":true"#));
        assert_eq!(
            fs::read(dir.path().join("note.md")).unwrap(),
            b"# Hello md\n"
        );

        let listed = raw_request(addr, b"GET /api/files HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(listed.contains("note.md"));
        assert_eq!(server.received().len(), 1);
        assert_eq!(server.received()[0].name, "note.md");

        let mut again =
            b"POST /upload?name=note.md HTTP/1.1\r\nHost: x\r\nContent-Length: 4\r\n\r\n".to_vec();
        again.extend_from_slice(b"new\n");
        let response = raw_request(addr, &again);
        assert!(response.contains("note (1).md"), "{response}");
        assert_eq!(fs::read(dir.path().join("note (1).md")).unwrap(), b"new\n");
    }

    #[test]
    fn rejects_oversized_declared_payload() {
        let dir = tempfile::tempdir().unwrap();
        let server = TransferServer::start(dir.path(), 0).unwrap();
        let request = format!(
            "POST /upload?name=a.md HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n",
            MAX_UPLOAD_BYTES + 1
        );
        let response = raw_request(server.local_addr(), request.as_bytes());
        assert!(response.starts_with("HTTP/1.1 413 Payload Too Large"));
        assert!(!dir.path().join("a.md").exists());
    }
}
