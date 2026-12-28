//! 更新下载内核：断点续传、SHA-256 校验、原子替换与可取消任务。
//!
//! 网络请求、完整性校验与最终替换都在 Rust 中完成，平台壳只需要展示进度并在完成后
//! 打开安装包。断点信息保存在目标文件旁的 `.part` 与 `.part.meta` 文件中。

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const USER_AGENT: &str = concat!("LiteMD/", env!("CARGO_PKG_VERSION"));
const CHUNK_SIZE: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadState {
    Idle,
    Downloading,
    Verifying,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadStatus {
    pub state: DownloadState,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub destination: String,
    pub error: Option<String>,
}

impl DownloadStatus {
    fn new(destination: &Path) -> Self {
        Self {
            state: DownloadState::Idle,
            downloaded: 0,
            total: None,
            destination: destination.display().to_string(),
            error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DownloadOptions {
    pub url: String,
    pub destination: PathBuf,
    pub expected_sha256: Option<String>,
    pub expected_size: Option<u64>,
    pub resume: bool,
}

#[derive(Debug)]
pub enum DownloadError {
    Cancelled,
    Io(std::io::Error),
    Http(String),
    HashMismatch { expected: String, actual: String },
    SizeMismatch { expected: u64, actual: u64 },
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "download cancelled"),
            Self::Io(error) => write!(f, "download io error: {error}"),
            Self::Http(message) => write!(f, "download http error: {message}"),
            Self::HashMismatch { expected, actual } => {
                write!(
                    f,
                    "download sha256 mismatch: expected {expected}, got {actual}"
                )
            }
            Self::SizeMismatch { expected, actual } => {
                write!(
                    f,
                    "download size mismatch: expected {expected}, got {actual}"
                )
            }
        }
    }
}

impl std::error::Error for DownloadError {}

impl From<std::io::Error> for DownloadError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// 后台下载任务；状态可轮询，可取消，Drop 时取消并等待线程结束。
pub struct DownloadTask {
    cancel: Arc<AtomicBool>,
    status: Arc<Mutex<DownloadStatus>>,
    done: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl DownloadTask {
    pub fn start(options: DownloadOptions) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(DownloadStatus::new(&options.destination)));
        let done = Arc::new(AtomicBool::new(false));
        let cancel_flag = Arc::clone(&cancel);
        let status_ref = Arc::clone(&status);
        let done_flag = Arc::clone(&done);
        let join = std::thread::spawn(move || {
            let result = run_download(options, &cancel_flag, &status_ref);
            let mut current = status_ref.lock().unwrap_or_else(|error| error.into_inner());
            match result {
                Ok(path) => {
                    current.state = DownloadState::Completed;
                    current.destination = path.display().to_string();
                }
                Err(DownloadError::Cancelled) => current.state = DownloadState::Cancelled,
                Err(error) => {
                    current.state = DownloadState::Failed;
                    current.error = Some(error.to_string());
                }
            }
            drop(current);
            done_flag.store(true, Ordering::Release);
        });
        Self {
            cancel,
            status,
            done,
            join: Mutex::new(Some(join)),
        }
    }

    pub fn status(&self) -> DownloadStatus {
        self.status
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    pub fn is_done(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }

    /// 等待任务结束，返回是否在超时前完成。
    pub fn wait(&self, timeout: Duration) -> bool {
        let start = Instant::now();
        while !self.is_done() {
            if start.elapsed() >= timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        true
    }
}

impl Drop for DownloadTask {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        if let Some(join) = self
            .join
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
        {
            let _ = join.join();
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PartialMeta {
    url: String,
    etag: Option<String>,
    total: Option<u64>,
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut value = path.as_os_str().to_os_string();
    value.push(suffix);
    PathBuf::from(value)
}

fn part_path(destination: &Path) -> PathBuf {
    append_suffix(destination, ".part")
}

fn meta_path(destination: &Path) -> PathBuf {
    append_suffix(destination, ".part.meta")
}

fn set_status(status: &Mutex<DownloadStatus>, update: impl FnOnce(&mut DownloadStatus)) {
    let mut current = status.lock().unwrap_or_else(|error| error.into_inner());
    update(&mut current);
}

fn read_meta(destination: &Path) -> Option<PartialMeta> {
    let bytes = fs::read(meta_path(destination)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_meta(destination: &Path, meta: &PartialMeta) -> Result<(), DownloadError> {
    fs::write(
        meta_path(destination),
        serde_json::to_vec(meta).unwrap_or_default(),
    )?;
    Ok(())
}

fn reset_partial(destination: &Path) {
    let _ = fs::remove_file(part_path(destination));
    let _ = fs::remove_file(meta_path(destination));
}

fn sha256_file(path: &Path) -> Result<String, DownloadError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; CHUNK_SIZE];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn normalize_sha256(value: &str) -> String {
    let value = value.trim();
    let value = match value.get(..7) {
        Some(prefix) if prefix.eq_ignore_ascii_case("sha256:") => &value[7..],
        _ => value,
    };
    value.trim().to_ascii_lowercase()
}

fn parse_content_range_total(value: &str) -> Option<u64> {
    let (_, range) = value.split_once(' ')?;
    let (_, total) = range.split_once('/')?;
    if total == "*" {
        return None;
    }
    total.trim().parse().ok()
}

fn sync_dir(path: &Path) {
    #[cfg(unix)]
    if let Ok(dir) = File::open(path) {
        let _ = dir.sync_all();
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn atomic_replace(part: &Path, destination: &Path) -> Result<(), DownloadError> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::rename(part, destination) {
        Ok(()) => {}
        Err(first_error) => {
            // Windows 上目标已存在时 rename 可能失败，先移除旧目标再重试。
            if destination.exists() && fs::remove_file(destination).is_ok() {
                fs::rename(part, destination)?;
            } else {
                return Err(DownloadError::Io(first_error));
            }
        }
    }
    if let Some(parent) = destination.parent() {
        sync_dir(parent);
    }
    Ok(())
}

fn fetch_partial_meta(destination: &Path, options: &DownloadOptions) -> (u64, Option<String>) {
    if !options.resume {
        reset_partial(destination);
        return (0, None);
    }
    let meta = read_meta(destination);
    let part = part_path(destination);
    let size = part.metadata().map(|item| item.len()).unwrap_or(0);
    if size == 0 {
        return (0, None);
    }
    match meta {
        Some(meta) if meta.url == options.url => (size, meta.etag),
        _ => {
            reset_partial(destination);
            (0, None)
        }
    }
}

fn run_download(
    options: DownloadOptions,
    cancel: &AtomicBool,
    status: &Mutex<DownloadStatus>,
) -> Result<PathBuf, DownloadError> {
    let destination = options.destination.clone();
    let part = part_path(&destination);
    if let Some(parent) = destination.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    let mut offset = 0u64;
    let mut stored_etag = None;
    if options.resume {
        let (size, etag) = fetch_partial_meta(&destination, &options);
        offset = size;
        stored_etag = etag;
        if size > 0 && options.expected_size == Some(size) {
            set_status(status, |current| {
                current.state = DownloadState::Verifying;
                current.downloaded = size;
                current.total = options.expected_size;
            });
            // 已下载完整但尚未替换：校验通过后直接完成。
            if let Some(expected) = options.expected_sha256.as_deref() {
                let expected = normalize_sha256(expected);
                let actual = sha256_file(&part)?;
                if actual != expected {
                    reset_partial(&destination);
                    return Err(DownloadError::HashMismatch { expected, actual });
                }
            }
            atomic_replace(&part, &destination)?;
            let _ = fs::remove_file(meta_path(&destination));
            return Ok(destination);
        }
    } else {
        reset_partial(&destination);
    }

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(30))
        .timeout_write(Duration::from_secs(30))
        .user_agent(USER_AGENT)
        .build();
    let mut restarted = false;
    let mut total = options.expected_size;

    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(DownloadError::Cancelled);
        }
        let mut request = agent.get(&options.url);
        if offset > 0 {
            request = request.set("Range", &format!("bytes={offset}-"));
            if let Some(etag) = stored_etag.as_deref() {
                request = request.set("If-Range", etag);
            }
        }
        let response = match request.call() {
            Ok(response) => response,
            Err(ureq::Error::Status(416, _)) if offset > 0 && !restarted => {
                reset_partial(&destination);
                offset = 0;
                stored_etag = None;
                restarted = true;
                continue;
            }
            Err(ureq::Error::Status(code, _)) => {
                return Err(DownloadError::Http(format!("HTTP status {code}")));
            }
            Err(error) => return Err(DownloadError::Http(error.to_string())),
        };
        let status_code = response.status();
        if status_code == 206 {
            if let Some(range) = response.header("Content-Range")
                && !range.starts_with(&format!("bytes {offset}-"))
            {
                if !restarted {
                    reset_partial(&destination);
                    offset = 0;
                    stored_etag = None;
                    restarted = true;
                    continue;
                }
                return Err(DownloadError::Http(format!(
                    "unexpected Content-Range: {range}"
                )));
            }
            if let Some(value) = response
                .header("Content-Range")
                .and_then(parse_content_range_total)
            {
                total = Some(value);
            }
        } else if status_code == 200 {
            if offset > 0 {
                // 服务器忽略 Range 或 ETag 已变化：从零重写。
                offset = 0;
                stored_etag = None;
            }
            total = response
                .header("Content-Length")
                .and_then(|value| value.parse::<u64>().ok())
                .or(options.expected_size);
        } else {
            return Err(DownloadError::Http(format!("HTTP status {status_code}")));
        }
        let etag = response.header("ETag").map(str::to_string);
        if status_code == 206 && stored_etag.is_some() && etag.is_some() && stored_etag != etag {
            if !restarted {
                reset_partial(&destination);
                offset = 0;
                stored_etag = None;
                restarted = true;
                continue;
            }
            return Err(DownloadError::Http(
                "server ETag changed during resume".to_string(),
            ));
        }
        if status_code == 206 {
            stored_etag = etag.or(stored_etag);
        } else {
            stored_etag = etag;
        }
        write_meta(
            &destination,
            &PartialMeta {
                url: options.url.clone(),
                etag: stored_etag.clone(),
                total,
            },
        )?;

        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(status_code == 206 && offset > 0)
            .truncate(!(status_code == 206 && offset > 0))
            .open(&part)?;
        file.set_len(offset)?;
        let mut reader = response.into_reader();
        let mut buffer = [0u8; CHUNK_SIZE];
        let mut downloaded = offset;
        set_status(status, |current| {
            current.state = DownloadState::Downloading;
            current.downloaded = downloaded;
            current.total = total;
            current.error = None;
        });
        loop {
            if cancel.load(Ordering::Acquire) {
                file.sync_all()?;
                return Err(DownloadError::Cancelled);
            }
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])?;
            downloaded += read as u64;
            set_status(status, |current| {
                current.downloaded = downloaded;
                current.total = total;
            });
        }
        file.sync_all()?;
        drop(file);
        if let Some(expected) = options.expected_size
            && downloaded != expected
        {
            return Err(DownloadError::SizeMismatch {
                expected,
                actual: downloaded,
            });
        }
        set_status(status, |current| {
            current.state = DownloadState::Verifying;
            current.downloaded = downloaded;
            current.total = total;
        });
        if let Some(expected) = options.expected_sha256.as_deref() {
            let expected = normalize_sha256(expected);
            let actual = sha256_file(&part)?;
            if actual != expected {
                reset_partial(&destination);
                return Err(DownloadError::HashMismatch { expected, actual });
            }
        }
        atomic_replace(&part, &destination)?;
        let _ = fs::remove_file(meta_path(&destination));
        return Ok(destination);
    }
}

#[cfg(test)]
mod tests;
