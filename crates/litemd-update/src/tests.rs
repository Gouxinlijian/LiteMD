use super::*;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::AtomicUsize;
use std::thread;
use tempfile::tempdir;

#[derive(Clone, Debug)]
struct RequestInfo {
    path: String,
    range: Option<String>,
    if_range: Option<String>,
}

#[derive(Clone)]
struct TestResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    delay: Option<(usize, Duration)>,
}

impl TestResponse {
    fn new(status: u16, body: Vec<u8>) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body,
            delay: None,
        }
    }

    fn with_header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_string(), value.into()));
        self
    }

    fn with_delay(mut self, chunk: usize, delay: Duration) -> Self {
        self.delay = Some((chunk, delay));
        self
    }
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        404 => "Not Found",
        416 => "Range Not Satisfiable",
        _ => "Status",
    }
}

fn read_request(stream: &mut TcpStream) -> Option<RequestInfo> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    while !buffer.windows(4).any(|window| window == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                if buffer.len() > 64 * 1024 {
                    return None;
                }
            }
        }
    }
    let text = String::from_utf8_lossy(&buffer);
    let mut lines = text.split("\r\n");
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let _method = parts.next()?;
    let path = parts.next()?.to_string();
    let mut range = None;
    let mut if_range = None;
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim().to_string();
            match name.as_str() {
                "range" => range = Some(value),
                "if-range" => if_range = Some(value),
                _ => {}
            }
        }
    }
    Some(RequestInfo {
        path,
        range,
        if_range,
    })
}

fn write_response(stream: &mut TcpStream, response: &TestResponse) {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\n",
        response.status,
        reason_phrase(response.status)
    );
    let has_length = response
        .headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("content-length"));
    if !has_length {
        head.push_str(&format!("Content-Length: {}\r\n", response.body.len()));
    }
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("Connection: close\r\n\r\n");
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    match response.delay {
        Some((chunk, delay)) => {
            for piece in response.body.chunks(chunk) {
                if stream.write_all(piece).is_err() {
                    return;
                }
                let _ = stream.flush();
                thread::sleep(delay);
            }
        }
        None => {
            let _ = stream.write_all(&response.body);
            let _ = stream.flush();
        }
    }
    let _ = stream.shutdown(Shutdown::Write);
}

struct TestServer {
    addr: std::net::SocketAddr,
    stop: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<RequestInfo>>>,
    join: Option<JoinHandle<()>>,
}

impl TestServer {
    fn start<F>(handler: F) -> Self
    where
        F: Fn(&RequestInfo) -> TestResponse + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
        listener
            .set_nonblocking(true)
            .expect("set test server nonblocking");
        let addr = listener.local_addr().expect("read test server address");
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop_thread = Arc::clone(&stop);
        let requests_thread = Arc::clone(&requests);
        let join = thread::spawn(move || {
            while !stop_thread.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let Some(request) = read_request(&mut stream) else {
                            continue;
                        };
                        requests_thread
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .push(request.clone());
                        let response = handler(&request);
                        write_response(&mut stream, &response);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            addr,
            stop,
            requests,
            join: Some(join),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }

    fn requests(&self) -> Vec<RequestInfo> {
        self.requests
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn payload(size: usize) -> Vec<u8> {
    (0..size)
        .map(|index| ((index * 31 + 7) % 251) as u8)
        .collect()
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    format!("{:x}", hasher.finalize())
}

fn finish(task: &DownloadTask) -> DownloadStatus {
    assert!(
        task.wait(Duration::from_secs(10)),
        "download task did not finish: {:?}",
        task.status()
    );
    task.status()
}

fn wait_until<F: FnMut() -> bool>(timeout: Duration, mut condition: F) -> bool {
    let start = Instant::now();
    loop {
        if condition() {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn downloads_verifies_sha256_and_cleans_partial_files() {
    let data = payload(150 * 1024);
    let server_data = data.clone();
    let server = TestServer::start(move |_request| {
        TestResponse::new(200, server_data.clone()).with_header("ETag", "\"v1\"")
    });
    let directory = tempdir().expect("create temp dir");
    let destination = directory.path().join("LiteMD.dmg");
    let options = DownloadOptions {
        url: server.url("/LiteMD.dmg"),
        destination: destination.clone(),
        expected_sha256: Some(format!("SHA256:{}", sha256_hex(&data).to_uppercase())),
        expected_size: Some(data.len() as u64),
        resume: false,
    };

    let task = DownloadTask::start(options);
    let status = finish(&task);
    assert_eq!(status.state, DownloadState::Completed, "{status:?}");
    assert_eq!(status.downloaded, data.len() as u64);
    assert_eq!(status.total, Some(data.len() as u64));
    assert_eq!(status.error, None);
    assert_eq!(fs::read(&destination).expect("read downloaded file"), data);
    assert!(!part_path(&destination).exists());
    assert!(!meta_path(&destination).exists());

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path, "/LiteMD.dmg");
    assert!(requests[0].range.is_none());
}

#[test]
fn resumes_partial_download_with_range_and_if_range() {
    let data = payload(140 * 1024);
    let offset = 50_000usize;
    let server_data = data.clone();
    let server = TestServer::start(move |request| {
        assert_eq!(request.if_range.as_deref(), Some("\"v1\""));
        let range = request.range.as_deref().expect("Range header");
        let start = range
            .strip_prefix("bytes=")
            .and_then(|value| value.strip_suffix('-'))
            .and_then(|value| value.parse::<usize>().ok())
            .expect("valid range header");
        assert_eq!(start, offset);
        TestResponse::new(206, server_data[start..].to_vec())
            .with_header("ETag", "\"v1\"")
            .with_header(
                "Content-Range",
                format!(
                    "bytes {start}-{}/{}",
                    server_data.len() - 1,
                    server_data.len()
                ),
            )
    });
    let directory = tempdir().expect("create temp dir");
    let destination = directory.path().join("LiteMD.dmg");
    let url = server.url("/LiteMD.dmg");
    let options = DownloadOptions {
        url: url.clone(),
        destination: destination.clone(),
        expected_sha256: Some(sha256_hex(&data)),
        expected_size: Some(data.len() as u64),
        resume: true,
    };
    fs::write(part_path(&destination), &data[..offset]).expect("write partial file");
    write_meta(
        &destination,
        &PartialMeta {
            url,
            etag: Some("\"v1\"".to_string()),
            total: Some(data.len() as u64),
        },
    )
    .expect("write partial metadata");

    let task = DownloadTask::start(options);
    let status = finish(&task);
    assert_eq!(status.state, DownloadState::Completed, "{status:?}");
    assert_eq!(fs::read(&destination).expect("read downloaded file"), data);
    assert!(!part_path(&destination).exists());
    assert!(!meta_path(&destination).exists());

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].range.as_deref(), Some("bytes=50000-"));
    assert_eq!(requests[0].if_range.as_deref(), Some("\"v1\""));
}

#[test]
fn restarts_when_server_ignores_range() {
    let data = payload(120 * 1024);
    let server_data = data.clone();
    let server = TestServer::start(move |_request| {
        TestResponse::new(200, server_data.clone()).with_header("ETag", "\"new\"")
    });
    let directory = tempdir().expect("create temp dir");
    let destination = directory.path().join("LiteMD.dmg");
    let url = server.url("/LiteMD.dmg");
    let options = DownloadOptions {
        url: url.clone(),
        destination: destination.clone(),
        expected_sha256: Some(sha256_hex(&data)),
        expected_size: Some(data.len() as u64),
        resume: true,
    };
    fs::write(part_path(&destination), vec![b'x'; 50_000]).expect("write stale partial file");
    write_meta(
        &destination,
        &PartialMeta {
            url,
            etag: Some("\"old\"".to_string()),
            total: Some(data.len() as u64),
        },
    )
    .expect("write partial metadata");

    let task = DownloadTask::start(options);
    let status = finish(&task);
    assert_eq!(status.state, DownloadState::Completed, "{status:?}");
    assert_eq!(fs::read(&destination).expect("read downloaded file"), data);
    assert!(!part_path(&destination).exists());

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].range.as_deref(), Some("bytes=50000-"));
    assert_eq!(requests[0].if_range.as_deref(), Some("\"old\""));
}

#[test]
fn restarts_when_etag_changes_during_partial_download() {
    let data = payload(150 * 1024);
    let offset = 60_000usize;
    let calls = Arc::new(AtomicUsize::new(0));
    let server_data = data.clone();
    let server_calls = Arc::clone(&calls);
    let server = TestServer::start(move |request| {
        let call = server_calls.fetch_add(1, Ordering::SeqCst);
        if call == 0 {
            assert_eq!(request.range.as_deref(), Some("bytes=60000-"));
            assert_eq!(request.if_range.as_deref(), Some("\"old\""));
            TestResponse::new(206, server_data[offset..].to_vec())
                .with_header("ETag", "\"new\"")
                .with_header(
                    "Content-Range",
                    format!(
                        "bytes {offset}-{}/{}",
                        server_data.len() - 1,
                        server_data.len()
                    ),
                )
        } else {
            assert!(request.range.is_none(), "restart must not send Range");
            TestResponse::new(200, server_data.clone()).with_header("ETag", "\"new\"")
        }
    });
    let directory = tempdir().expect("create temp dir");
    let destination = directory.path().join("LiteMD.dmg");
    let url = server.url("/LiteMD.dmg");
    let options = DownloadOptions {
        url: url.clone(),
        destination: destination.clone(),
        expected_sha256: Some(sha256_hex(&data)),
        expected_size: Some(data.len() as u64),
        resume: true,
    };
    fs::write(part_path(&destination), vec![b'z'; offset]).expect("write stale partial file");
    write_meta(
        &destination,
        &PartialMeta {
            url,
            etag: Some("\"old\"".to_string()),
            total: Some(data.len() as u64),
        },
    )
    .expect("write partial metadata");

    let task = DownloadTask::start(options);
    let status = finish(&task);
    assert_eq!(status.state, DownloadState::Completed, "{status:?}");
    assert_eq!(fs::read(&destination).expect("read downloaded file"), data);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(!part_path(&destination).exists());
}

#[test]
fn completes_from_full_partial_without_network() {
    let data = payload(40 * 1024);
    let server = TestServer::start(|_request| TestResponse::new(500, Vec::new()));
    let directory = tempdir().expect("create temp dir");
    let destination = directory.path().join("LiteMD.dmg");
    let url = server.url("/LiteMD.dmg");
    let options = DownloadOptions {
        url: url.clone(),
        destination: destination.clone(),
        expected_sha256: Some(sha256_hex(&data)),
        expected_size: Some(data.len() as u64),
        resume: true,
    };
    fs::write(part_path(&destination), &data).expect("write complete partial file");
    write_meta(
        &destination,
        &PartialMeta {
            url,
            etag: Some("\"v1\"".to_string()),
            total: Some(data.len() as u64),
        },
    )
    .expect("write partial metadata");

    let task = DownloadTask::start(options);
    let status = finish(&task);
    assert_eq!(status.state, DownloadState::Completed, "{status:?}");
    assert_eq!(fs::read(&destination).expect("read downloaded file"), data);
    assert!(server.requests().is_empty());
    assert!(!part_path(&destination).exists());
    assert!(!meta_path(&destination).exists());
}

#[test]
fn hash_mismatch_removes_partial_and_reports_error() {
    let data = payload(30 * 1024);
    let server_data = data.clone();
    let server = TestServer::start(move |_request| {
        TestResponse::new(200, server_data.clone()).with_header("ETag", "\"v1\"")
    });
    let directory = tempdir().expect("create temp dir");
    let destination = directory.path().join("LiteMD.dmg");
    let options = DownloadOptions {
        url: server.url("/LiteMD.dmg"),
        destination: destination.clone(),
        expected_sha256: Some("00".repeat(32)),
        expected_size: Some(data.len() as u64),
        resume: false,
    };

    let task = DownloadTask::start(options);
    let status = finish(&task);
    assert_eq!(status.state, DownloadState::Failed, "{status:?}");
    let error = status.error.as_deref().unwrap_or("");
    assert!(error.contains("sha256 mismatch"), "{error}");
    assert!(!destination.exists());
    assert!(!part_path(&destination).exists());
    assert!(!meta_path(&destination).exists());
}

#[test]
fn size_mismatch_keeps_partial_for_resume() {
    let data = payload(10 * 1024);
    let server_data = data.clone();
    let server = TestServer::start(move |_request| {
        TestResponse::new(200, server_data.clone()).with_header("ETag", "\"v1\"")
    });
    let directory = tempdir().expect("create temp dir");
    let destination = directory.path().join("LiteMD.dmg");
    let options = DownloadOptions {
        url: server.url("/LiteMD.dmg"),
        destination: destination.clone(),
        expected_sha256: None,
        expected_size: Some(20 * 1024),
        resume: false,
    };

    let task = DownloadTask::start(options);
    let status = finish(&task);
    assert_eq!(status.state, DownloadState::Failed, "{status:?}");
    let error = status.error.as_deref().unwrap_or("");
    assert!(error.contains("size mismatch"), "{error}");
    assert!(!destination.exists());
    let partial = part_path(&destination);
    assert!(partial.exists());
    assert_eq!(
        fs::metadata(&partial).expect("metadata of partial").len(),
        data.len() as u64
    );
    assert!(meta_path(&destination).exists());
}

#[test]
fn cancel_preserves_partial_and_marks_cancelled() {
    let data = payload(1024 * 1024);
    let server_data = data.clone();
    let server = TestServer::start(move |_request| {
        TestResponse::new(200, server_data.clone())
            .with_header("ETag", "\"v1\"")
            .with_delay(4096, Duration::from_millis(2))
    });
    let directory = tempdir().expect("create temp dir");
    let destination = directory.path().join("LiteMD.dmg");
    let options = DownloadOptions {
        url: server.url("/LiteMD.dmg"),
        destination: destination.clone(),
        expected_sha256: Some(sha256_hex(&data)),
        expected_size: Some(data.len() as u64),
        resume: false,
    };

    let task = DownloadTask::start(options);
    assert!(
        wait_until(Duration::from_secs(5), || task.status().downloaded > 0),
        "download never produced progress: {:?}",
        task.status()
    );
    task.cancel();
    let status = finish(&task);
    assert_eq!(status.state, DownloadState::Cancelled, "{status:?}");
    assert!(!destination.exists());
    let partial = part_path(&destination);
    assert!(partial.exists());
    assert!(fs::metadata(&partial).expect("metadata of partial").len() > 0);
}

#[test]
fn reports_http_error_status() {
    let server = TestServer::start(|_request| TestResponse::new(404, Vec::new()));
    let directory = tempdir().expect("create temp dir");
    let destination = directory.path().join("LiteMD.dmg");
    let options = DownloadOptions {
        url: server.url("/missing"),
        destination: destination.clone(),
        expected_sha256: None,
        expected_size: None,
        resume: false,
    };

    let task = DownloadTask::start(options);
    let status = finish(&task);
    assert_eq!(status.state, DownloadState::Failed, "{status:?}");
    let error = status.error.as_deref().unwrap_or("");
    assert!(error.contains("HTTP status 404"), "{error}");
    assert!(!destination.exists());
}

#[test]
fn normalizes_sha256_and_parses_content_range() {
    assert_eq!(normalize_sha256("  SHA256:ABC123  "), "abc123");
    assert_eq!(normalize_sha256("sha256: abc "), "abc");
    assert_eq!(normalize_sha256("abcdef"), "abcdef");
    assert_eq!(parse_content_range_total("bytes 0-99/100"), Some(100));
    assert_eq!(parse_content_range_total("bytes 0-99/*"), None);
    assert_eq!(parse_content_range_total("invalid"), None);
}
