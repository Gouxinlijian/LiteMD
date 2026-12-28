//! LiteMD 对外 FFI 层：为 Swift、Kotlin、C# 壳提供统一接口。
//!
//! 以 JSON 字符串承载内核/存储数据：Swift / Kotlin 走 UniFFI，
//! C# 走下方的 C ABI（P/Invoke）；局域网传书为 Android 专属对象接口。

use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use litemd_core::{Bookmark, Preferences, ReadingProgress};
use litemd_layout::Layout;
use litemd_storage::{Storage, StorageError};
use litemd_update::{DownloadOptions, DownloadTask};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

uniffi::setup_scaffolding!();

#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum LiteMdError {
    InvalidInput(String),
}

impl std::fmt::Display for LiteMdError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LiteMdError::InvalidInput(message) => write!(f, "invalid input: {message}"),
        }
    }
}

impl std::error::Error for LiteMdError {}

#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[uniffi::export]
pub fn storage_preferences_json(root: String) -> Result<String, LiteMdError> {
    data_preferences(&root)
        .map_err(invalid_input)
        .and_then(|value| to_json(&value))
}

#[uniffi::export]
pub fn storage_save_preferences_json(
    root: String,
    preferences_json: String,
) -> Result<(), LiteMdError> {
    data_save_preferences(&root, &preferences_json)
        .map(|_| ())
        .map_err(invalid_input)
}

#[uniffi::export]
pub fn storage_reading_progress_json(root: String) -> Result<String, LiteMdError> {
    data_reading_progress(&root)
        .map_err(invalid_input)
        .and_then(|value| to_json(&value))
}

#[uniffi::export]
pub fn storage_save_reading_progress_json(
    root: String,
    progress_list_json: String,
) -> Result<(), LiteMdError> {
    data_save_reading_progress(&root, &progress_list_json)
        .map(|_| ())
        .map_err(invalid_input)
}

#[uniffi::export]
pub fn storage_upsert_reading_progress_json(
    root: String,
    progress_json: String,
) -> Result<String, LiteMdError> {
    data_upsert_reading_progress(&root, &progress_json)
        .map_err(invalid_input)
        .and_then(|value| to_json(&value))
}

#[uniffi::export]
pub fn storage_remove_reading_progress(
    root: String,
    document_id: String,
) -> Result<bool, LiteMdError> {
    data_remove_reading_progress(&root, &document_id)
        .and_then(|value| value.as_bool().ok_or_else(|| "bool expected".to_string()))
        .map_err(invalid_input)
}

#[uniffi::export]
pub fn storage_recent_files_json(root: String) -> Result<String, LiteMdError> {
    data_recent_files(&root)
        .map_err(invalid_input)
        .and_then(|value| to_json(&value))
}

#[uniffi::export]
pub fn storage_record_recent(
    root: String,
    document_id: String,
    path: String,
    title: String,
    now: u64,
) -> Result<String, LiteMdError> {
    data_record_recent(&root, &document_id, &path, &title, now)
        .map_err(invalid_input)
        .and_then(|value| to_json(&value))
}

#[uniffi::export]
pub fn storage_toggle_recent_pin(
    root: String,
    document_id: String,
) -> Result<Option<bool>, LiteMdError> {
    let value = data_toggle_recent_pin(&root, &document_id).map_err(invalid_input)?;
    if value.is_null() {
        Ok(None)
    } else {
        value
            .as_bool()
            .map(Some)
            .ok_or_else(|| invalid_input("bool expected"))
    }
}

#[uniffi::export]
pub fn storage_remove_recent(root: String, document_id: String) -> Result<bool, LiteMdError> {
    data_remove_recent(&root, &document_id)
        .and_then(|value| value.as_bool().ok_or_else(|| "bool expected".to_string()))
        .map_err(invalid_input)
}

#[uniffi::export]
pub fn storage_bookmarks_json(root: String) -> Result<String, LiteMdError> {
    data_bookmarks(&root)
        .map_err(invalid_input)
        .and_then(|value| to_json(&value))
}

#[uniffi::export]
pub fn storage_add_bookmark_json(
    root: String,
    bookmark_json: String,
) -> Result<String, LiteMdError> {
    data_add_bookmark(&root, &bookmark_json)
        .map_err(invalid_input)
        .and_then(|value| to_json(&value))
}

#[uniffi::export]
pub fn storage_remove_bookmark(root: String, bookmark_id: String) -> Result<bool, LiteMdError> {
    data_remove_bookmark(&root, &bookmark_id)
        .and_then(|value| value.as_bool().ok_or_else(|| "bool expected".to_string()))
        .map_err(invalid_input)
}

#[uniffi::export]
pub fn storage_bookmarks_for_document_json(
    root: String,
    document_id: String,
) -> Result<String, LiteMdError> {
    data_bookmarks_for_document(&root, &document_id)
        .map_err(invalid_input)
        .and_then(|value| to_json(&value))
}

#[uniffi::export]
pub fn update_info_json(
    release_json: String,
    current_version: String,
    platform: String,
) -> Result<String, LiteMdError> {
    data_update_info(&release_json, &current_version, &platform)
        .map_err(invalid_input)
        .and_then(|value| to_json(&value))
}

/// 按需解析文档句柄：打开文件时只建立块索引，平台端按区间取块。
#[derive(uniffi::Object)]
pub struct DocumentHandle {
    inner: DocumentInner,
}

enum DocumentInner {
    Full(Box<litemd_document::Document>),
    Streaming(litemd_document::StreamingDocument),
}

impl DocumentHandle {
    fn id(&self) -> &str {
        match &self.inner {
            DocumentInner::Full(document) => document.id(),
            DocumentInner::Streaming(document) => document.id(),
        }
    }

    fn path(&self) -> Option<&std::path::Path> {
        match &self.inner {
            DocumentInner::Full(document) => document.path(),
            DocumentInner::Streaming(document) => document.path(),
        }
    }

    fn outline_vec(&self) -> Vec<litemd_core::OutlineItem> {
        match &self.inner {
            DocumentInner::Full(document) => document.outline().to_vec(),
            DocumentInner::Streaming(document) => document.outline_snapshot(),
        }
    }

    fn search_matches(&self, query: &str, case_sensitive: bool) -> Vec<litemd_core::SearchMatch> {
        match &self.inner {
            DocumentInner::Full(document) => document.search(query, case_sensitive),
            DocumentInner::Streaming(document) => document.search(query, case_sensitive),
        }
    }
}

#[uniffi::export]
impl DocumentHandle {
    pub fn block_count(&self) -> u32 {
        match &self.inner {
            DocumentInner::Full(document) => document.block_count() as u32,
            DocumentInner::Streaming(document) => document.block_count() as u32,
        }
    }

    pub fn word_count(&self) -> u32 {
        match &self.inner {
            DocumentInner::Full(document) => document.word_count() as u32,
            DocumentInner::Streaming(document) => document.word_count() as u32,
        }
    }

    pub fn outline_json(&self) -> Result<String, LiteMdError> {
        match &self.inner {
            DocumentInner::Full(document) => document
                .outline_range_json(0, usize::MAX)
                .map_err(invalid_input),
            DocumentInner::Streaming(document) => document
                .outline_range_json(0, usize::MAX)
                .map_err(invalid_input),
        }
    }

    pub fn outline_count(&self) -> u32 {
        match &self.inner {
            DocumentInner::Full(document) => document.outline_count() as u32,
            DocumentInner::Streaming(document) => document.outline_count() as u32,
        }
    }

    pub fn outline_section_count(&self) -> u32 {
        match &self.inner {
            DocumentInner::Full(document) => document.outline_section_count() as u32,
            DocumentInner::Streaming(document) => document.outline_section_count() as u32,
        }
    }

    pub fn outline_section_range_json(
        &self,
        start: u32,
        count: u32,
    ) -> Result<String, LiteMdError> {
        match &self.inner {
            DocumentInner::Full(document) => document
                .outline_section_range_json(start as usize, count as usize)
                .map_err(invalid_input),
            DocumentInner::Streaming(document) => document
                .outline_section_range_json(start as usize, count as usize)
                .map_err(invalid_input),
        }
    }

    pub fn outline_chapter_number(&self, index: u32) -> u32 {
        match &self.inner {
            DocumentInner::Full(document) => document.outline_chapter_number(index as usize) as u32,
            DocumentInner::Streaming(document) => {
                document.outline_chapter_number(index as usize) as u32
            }
        }
    }

    pub fn outline_section_chapter_number(&self, index: u32) -> u32 {
        match &self.inner {
            DocumentInner::Full(document) => {
                document.outline_section_chapter_number(index as usize) as u32
            }
            DocumentInner::Streaming(document) => {
                document.outline_section_chapter_number(index as usize) as u32
            }
        }
    }

    /// 基于已映射的文档内容生成元数据，平台端无需保存整篇源码副本。
    pub fn meta_json(&self, path: String, modified_at: u64) -> Result<String, LiteMdError> {
        let meta = match &self.inner {
            DocumentInner::Full(document) => document.meta(path, modified_at),
            DocumentInner::Streaming(document) => document.meta(path, modified_at),
        };
        to_json(&meta)
    }

    pub fn outline_range_json(&self, start: u32, count: u32) -> Result<String, LiteMdError> {
        match &self.inner {
            DocumentInner::Full(document) => document
                .outline_range_json(start as usize, count as usize)
                .map_err(invalid_input),
            DocumentInner::Streaming(document) => document
                .outline_range_json(start as usize, count as usize)
                .map_err(invalid_input),
        }
    }

    /// 返回指定块所属的最近标题（JSON 对象或 `null`）。
    pub fn section_for_block_json(&self, block_index: u32) -> Result<String, LiteMdError> {
        let section = match &self.inner {
            DocumentInner::Full(document) => document.section_for_block(block_index as usize),
            DocumentInner::Streaming(document) => document.section_for_block(block_index as usize),
        };
        to_json(&section)
    }

    /// 按标题锚点定位顶层块索引；JSON 数字或 `null`。
    pub fn block_for_anchor_json(&self, anchor: &str) -> Result<String, LiteMdError> {
        let block = match &self.inner {
            DocumentInner::Full(document) => document.block_for_anchor(anchor),
            DocumentInner::Streaming(document) => document.block_for_anchor(anchor),
        };
        to_json(&block)
    }

    pub fn blocks_json(&self, start: u32, count: u32) -> Result<String, LiteMdError> {
        match &self.inner {
            DocumentInner::Full(document) => document
                .range_json(start as usize, count as usize)
                .map_err(invalid_input),
            DocumentInner::Streaming(document) => {
                serde_json::to_string(&document.blocks_in_range(start as usize, count as usize))
                    .map_err(invalid_input)
            }
        }
    }

    /// 热路径二进制块列表：版本化 `LMD2` 消息，避免 JSON 序列化。
    pub fn blocks_binary(&self, start: u32, count: u32) -> Result<Vec<u8>, LiteMdError> {
        let blocks = match &self.inner {
            DocumentInner::Full(document) => {
                document.blocks_in_range(start as usize, count as usize)
            }
            DocumentInner::Streaming(document) => {
                document.blocks_in_range(start as usize, count as usize)
            }
        };
        litemd_contract::encode_blocks(&blocks).map_err(invalid_input)
    }

    /// 热路径二进制大纲。
    pub fn outline_binary(&self) -> Result<Vec<u8>, LiteMdError> {
        let outline = self.outline_vec();
        litemd_contract::encode_outline(&outline).map_err(invalid_input)
    }

    pub fn search_json(&self, query: String, case_sensitive: bool) -> Result<String, LiteMdError> {
        let matches = self.search_matches(&query, case_sensitive);
        to_json(&matches)
    }

    /// 渐进式句柄是否已完成后台全量索引；全量句柄恒为 true。
    pub fn is_fully_indexed(&self) -> bool {
        match &self.inner {
            DocumentInner::Full(_) => true,
            DocumentInner::Streaming(document) => document.is_fully_indexed(),
        }
    }
}

#[uniffi::export]
pub fn document_open(
    document_id: String,
    path: String,
) -> Result<Arc<DocumentHandle>, LiteMdError> {
    let inner = litemd_document::Document::open(document_id, path).map_err(invalid_input)?;
    Ok(Arc::new(DocumentHandle {
        inner: DocumentInner::Full(Box::new(inner)),
    }))
}

#[uniffi::export]
pub fn document_from_source(
    document_id: String,
    source: String,
) -> Result<Arc<DocumentHandle>, LiteMdError> {
    let inner =
        litemd_document::Document::from_source(document_id, source).map_err(invalid_input)?;
    Ok(Arc::new(DocumentHandle {
        inner: DocumentInner::Full(Box::new(inner)),
    }))
}

/// 渐进式打开：首屏只建立前缀索引，后台补全整篇。
#[uniffi::export]
pub fn document_open_streaming(
    document_id: String,
    path: String,
) -> Result<Arc<DocumentHandle>, LiteMdError> {
    let inner =
        litemd_document::StreamingDocument::open(document_id, path).map_err(invalid_input)?;
    Ok(Arc::new(DocumentHandle {
        inner: DocumentInner::Streaming(inner),
    }))
}

#[uniffi::export]
pub fn document_from_source_streaming(
    document_id: String,
    source: String,
) -> Result<Arc<DocumentHandle>, LiteMdError> {
    let inner = litemd_document::StreamingDocument::from_source(document_id, source)
        .map_err(invalid_input)?;
    Ok(Arc::new(DocumentHandle {
        inner: DocumentInner::Streaming(inner),
    }))
}

/// 布局句柄：平台壳测量可见块高度并回报，Rust 负责前缀和与虚拟窗口计算。
#[derive(uniffi::Object)]
pub struct LayoutHandle {
    inner: Mutex<Layout>,
}

impl LayoutHandle {
    fn lock_layout(&self) -> std::sync::MutexGuard<'_, Layout> {
        self.inner.lock().unwrap_or_else(|error| error.into_inner())
    }
}

#[uniffi::export]
impl LayoutHandle {
    pub fn block_count(&self) -> u32 {
        self.lock_layout().block_count() as u32
    }

    pub fn total_height(&self) -> f64 {
        self.lock_layout().total_height()
    }

    pub fn height(&self, index: u32) -> Option<f64> {
        self.lock_layout().height(index as usize).map(f64::from)
    }

    pub fn set_height(&self, index: u32, height: f32) -> Result<(), LiteMdError> {
        self.lock_layout()
            .set_height(index as usize, height)
            .map_err(|error| invalid_input(error.to_string()))
    }

    pub fn set_heights(&self, start: u32, heights: Vec<f32>) -> Result<(), LiteMdError> {
        self.lock_layout()
            .set_heights(start as usize, &heights)
            .map_err(|error| invalid_input(error.to_string()))
    }

    pub fn resize(&self, block_count: u32) -> Result<(), LiteMdError> {
        self.lock_layout()
            .resize(block_count as usize)
            .map_err(|error| invalid_input(error.to_string()))
    }

    pub fn visible_range_json(
        &self,
        scroll_top: f64,
        viewport: f64,
    ) -> Result<String, LiteMdError> {
        let range = self.lock_layout().visible_range(scroll_top, viewport);
        to_json(&json!({ "start": range.start, "end": range.end }))
    }

    pub fn block_offset_json(&self, index: u32) -> Result<String, LiteMdError> {
        let layout = self.lock_layout();
        let top = layout
            .block_top(index as usize)
            .ok_or_else(|| invalid_input(format!("block index {index} is out of bounds")))?;
        let bottom = layout
            .block_bottom(index as usize)
            .ok_or_else(|| invalid_input(format!("block index {index} is out of bounds")))?;
        to_json(&json!({ "top": top, "bottom": bottom }))
    }

    pub fn anchor_offset(&self, index: u32, viewport: f64, ratio: f32) -> Option<f64> {
        self.lock_layout()
            .anchor_offset(index as usize, viewport, ratio)
    }

    pub fn block_at_offset(&self, offset: f64) -> Option<u32> {
        self.lock_layout()
            .block_at_offset(offset)
            .map(|index| index as u32)
    }
}

#[uniffi::export]
pub fn layout_new(block_count: u32, default_height: f32) -> Result<Arc<LayoutHandle>, LiteMdError> {
    let layout = Layout::new(block_count as usize, default_height)
        .map_err(|error| invalid_input(error.to_string()))?;
    Ok(Arc::new(LayoutHandle {
        inner: Mutex::new(layout),
    }))
}

fn layout_handle_ref<'a>(handle: *const LayoutHandle) -> Result<&'a LayoutHandle, String> {
    if handle.is_null() {
        return Err("null layout handle".to_string());
    }
    // SAFETY: 调用方保证句柄来自本库且释放前保持有效。
    Ok(unsafe { &*handle })
}

/// 创建布局句柄；成功时 `out_handle` 接收句柄，需用 `litemd_layout_free` 释放。
///
/// # Safety
///
/// `out_handle` 必须指向可写的句柄指针。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn litemd_layout_new(
    block_count: u32,
    default_height: f32,
    out_handle: *mut *mut LayoutHandle,
) -> *mut c_char {
    ffi_envelope(|| {
        if out_handle.is_null() {
            return Err("null out_handle".to_string());
        }
        // SAFETY: out_handle 已确认非空，由调用方提供。
        unsafe { *out_handle = std::ptr::null_mut() };
        let layout =
            Layout::new(block_count as usize, default_height).map_err(|error| error.to_string())?;
        let handle = Arc::new(LayoutHandle {
            inner: Mutex::new(layout),
        });
        // SAFETY: Arc::into_raw 所有权转交调用方，由 litemd_layout_free 回收。
        unsafe { *out_handle = Arc::into_raw(handle) as *mut LayoutHandle };
        Ok(Value::Null)
    })
}

/// 释放布局句柄，空指针安全。
///
/// # Safety
///
/// `handle` 必须是本库返回且尚未释放的句柄，或空指针。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn litemd_layout_free(handle: *mut LayoutHandle) {
    if !handle.is_null() {
        // SAFETY: 句柄由 Arc::into_raw 取得，调用方释放一次；空指针已排除。
        unsafe {
            drop(Arc::from_raw(handle));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_layout_info_json(handle: *const LayoutHandle) -> *mut c_char {
    ffi_envelope_json(|| {
        let handle = layout_handle_ref(handle)?;
        let layout = handle.lock_layout();
        serde_json::to_string(&json!({
            "block_count": layout.block_count(),
            "total_height": layout.total_height(),
        }))
        .map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_layout_set_height_json(
    handle: *const LayoutHandle,
    index: u32,
    height: f32,
) -> *mut c_char {
    ffi_envelope(|| {
        let handle = layout_handle_ref(handle)?;
        handle
            .lock_layout()
            .set_height(index as usize, height)
            .map_err(|error| error.to_string())?;
        Ok(Value::Null)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_layout_set_heights_json(
    handle: *const LayoutHandle,
    start: u32,
    heights_json: *const c_char,
) -> *mut c_char {
    ffi_envelope(|| {
        let handle = layout_handle_ref(handle)?;
        let heights: Vec<f32> =
            serde_json::from_str(cstr_to_str(heights_json)?).map_err(|error| error.to_string())?;
        handle
            .lock_layout()
            .set_heights(start as usize, &heights)
            .map_err(|error| error.to_string())?;
        Ok(Value::Null)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_layout_resize_json(
    handle: *const LayoutHandle,
    block_count: u32,
) -> *mut c_char {
    ffi_envelope(|| {
        let handle = layout_handle_ref(handle)?;
        handle
            .lock_layout()
            .resize(block_count as usize)
            .map_err(|error| error.to_string())?;
        Ok(Value::Null)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_layout_visible_range_json(
    handle: *const LayoutHandle,
    scroll_top: f64,
    viewport: f64,
) -> *mut c_char {
    ffi_envelope_json(|| {
        let handle = layout_handle_ref(handle)?;
        let range = handle.lock_layout().visible_range(scroll_top, viewport);
        serde_json::to_string(&json!({ "start": range.start, "end": range.end }))
            .map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_layout_block_offset_json(
    handle: *const LayoutHandle,
    index: u32,
) -> *mut c_char {
    ffi_envelope_json(|| {
        let handle = layout_handle_ref(handle)?;
        let layout = handle.lock_layout();
        let top = layout
            .block_top(index as usize)
            .ok_or_else(|| format!("block index {index} is out of bounds"))?;
        let bottom = layout
            .block_bottom(index as usize)
            .ok_or_else(|| format!("block index {index} is out of bounds"))?;
        serde_json::to_string(&json!({ "top": top, "bottom": bottom }))
            .map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_layout_anchor_offset_json(
    handle: *const LayoutHandle,
    index: u32,
    viewport: f64,
    ratio: f32,
) -> *mut c_char {
    ffi_envelope_json(|| {
        let handle = layout_handle_ref(handle)?;
        let offset = handle
            .lock_layout()
            .anchor_offset(index as usize, viewport, ratio)
            .ok_or_else(|| format!("block index {index} is out of bounds"))?;
        serde_json::to_string(&json!({ "offset": offset })).map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_layout_block_at_offset_json(
    handle: *const LayoutHandle,
    offset: f64,
) -> *mut c_char {
    ffi_envelope_json(|| {
        let handle = layout_handle_ref(handle)?;
        serde_json::to_string(&json!({
            "index": handle.lock_layout().block_at_offset(offset),
        }))
        .map_err(|error| error.to_string())
    })
}

/// 增量搜索会话：后台线程逐块搜索，调用方按批次拉取结果，可随时取消。
#[derive(uniffi::Object)]
pub struct SearchHandle {
    receiver: Mutex<Receiver<litemd_core::SearchMatch>>,
    cancel: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for SearchHandle {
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

impl SearchHandle {
    fn next_batch(&self, max_results: u32, timeout_ms: u32) -> Vec<litemd_core::SearchMatch> {
        let max_results = max_results.max(1) as usize;
        let receiver = self
            .receiver
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut matches = Vec::new();
        if timeout_ms > 0 {
            match receiver.recv_timeout(Duration::from_millis(u64::from(timeout_ms))) {
                Ok(item) => matches.push(item),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.done.store(true, Ordering::Release);
                }
            }
        }
        while matches.len() < max_results {
            match receiver.try_recv() {
                Ok(item) => matches.push(item),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.done.store(true, Ordering::Release);
                    break;
                }
            }
        }
        matches
    }
}

#[uniffi::export]
impl SearchHandle {
    pub fn next_batch_json(
        &self,
        max_results: u32,
        timeout_ms: u32,
    ) -> Result<String, LiteMdError> {
        to_json(&self.next_batch(max_results, timeout_ms))
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    pub fn is_done(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }
}

fn start_search(
    document: Arc<DocumentHandle>,
    query: String,
    case_sensitive: bool,
) -> Arc<SearchHandle> {
    let cancel = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = mpsc::channel::<litemd_core::SearchMatch>();
    let cancel_flag = Arc::clone(&cancel);
    let done_flag = Arc::clone(&done);
    let join = std::thread::spawn(move || {
        let on_match = |item| sender.send(item).is_ok();
        match &document.inner {
            DocumentInner::Full(document) => {
                document.search_cancellable(&query, case_sensitive, &cancel_flag, on_match);
            }
            DocumentInner::Streaming(document) => {
                document.search_cancellable(&query, case_sensitive, &cancel_flag, on_match);
            }
        }
        done_flag.store(true, Ordering::Release);
    });
    Arc::new(SearchHandle {
        receiver: Mutex::new(receiver),
        cancel,
        done,
        join: Mutex::new(Some(join)),
    })
}

/// 启动增量搜索，立即返回可拉取、可取消的会话。
#[uniffi::export]
pub fn document_search_start(
    handle: Arc<DocumentHandle>,
    query: String,
    case_sensitive: bool,
) -> Result<Arc<SearchHandle>, LiteMdError> {
    Ok(start_search(handle, query, case_sensitive))
}

/// 更新下载任务句柄：后台线程完成下载、校验和原子替换，调用方轮询状态。
#[derive(uniffi::Object)]
pub struct DownloadHandle {
    task: DownloadTask,
}

#[uniffi::export]
impl DownloadHandle {
    pub fn status_json(&self) -> Result<String, LiteMdError> {
        to_json(&self.task.status())
    }

    pub fn cancel(&self) {
        self.task.cancel();
    }

    pub fn is_done(&self) -> bool {
        self.task.is_done()
    }
}

fn update_options(
    url: String,
    destination: String,
    expected_sha256: Option<String>,
    expected_size: Option<u64>,
    resume: bool,
) -> DownloadOptions {
    let expected_sha256 = expected_sha256.and_then(|value| {
        let trimmed = value.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    });
    DownloadOptions {
        url,
        destination: std::path::PathBuf::from(destination),
        expected_sha256,
        expected_size,
        resume,
    }
}

/// 启动 Rust 内核下载任务，返回可轮询/取消的句柄。
#[uniffi::export]
pub fn update_download_start(
    url: String,
    destination: String,
    expected_sha256: Option<String>,
    expected_size: Option<u64>,
    resume: bool,
) -> Arc<DownloadHandle> {
    Arc::new(DownloadHandle {
        task: DownloadTask::start(update_options(
            url,
            destination,
            expected_sha256,
            expected_size,
            resume,
        )),
    })
}

/// Android 局域网传书服务（UniFFI 对象）。
#[derive(uniffi::Object)]
pub struct TransferService {
    server: Mutex<Option<litemd_transfer::TransferServer>>,
}

#[uniffi::export]
impl TransferService {
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self {
            server: Mutex::new(None),
        }
    }

    /// 在 `0.0.0.0:port` 启动服务，返回供电脑浏览器访问的地址。
    pub fn start(&self, inbox_dir: String, port: u16) -> Result<String, LiteMdError> {
        let mut guard = self
            .server
            .lock()
            .map_err(|_| invalid_input("transfer state lock poisoned"))?;
        if guard.is_some() {
            return Err(invalid_input("transfer server is already started"));
        }
        let server =
            litemd_transfer::TransferServer::start(inbox_dir, port).map_err(invalid_input)?;
        let url = server.url();
        *guard = Some(server);
        Ok(url)
    }

    pub fn stop(&self) {
        if let Ok(mut guard) = self.server.lock() {
            if let Some(mut server) = guard.take() {
                server.shutdown();
            }
        }
    }

    pub fn url(&self) -> Option<String> {
        let guard = self.server.lock().ok()?;
        guard.as_ref().map(|server| server.url())
    }

    pub fn received_json(&self) -> Result<String, LiteMdError> {
        let guard = self
            .server
            .lock()
            .map_err(|_| invalid_input("transfer state lock poisoned"))?;
        let files = guard
            .as_ref()
            .map(|server| server.received())
            .unwrap_or_default();
        to_json(&files)
    }
}

impl Default for TransferService {
    fn default() -> Self {
        Self::new()
    }
}

fn parse_input<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|error| error.to_string())
}

fn with_storage<T: Serialize>(
    root: &str,
    operation: impl FnOnce(&Storage) -> Result<T, StorageError>,
) -> Result<Value, String> {
    let storage = Storage::new(root).map_err(|error| error.to_string())?;
    let output = operation(&storage).map_err(|error| error.to_string())?;
    serde_json::to_value(output).map_err(|error| error.to_string())
}

fn data_preferences(root: &str) -> Result<Value, String> {
    with_storage(root, |storage| storage.preferences())
}

fn data_save_preferences(root: &str, preferences_json: &str) -> Result<Value, String> {
    let preferences: Preferences = parse_input(preferences_json)?;
    with_storage(root, |storage| storage.save_preferences(&preferences))
}

fn data_reading_progress(root: &str) -> Result<Value, String> {
    with_storage(root, |storage| storage.reading_progress())
}

fn data_save_reading_progress(root: &str, progress_list_json: &str) -> Result<Value, String> {
    let progress_list: litemd_core::ReadingProgressList = parse_input(progress_list_json)?;
    with_storage(root, |storage| {
        storage.save_reading_progress(&progress_list)
    })
}

fn data_upsert_reading_progress(root: &str, progress_json: &str) -> Result<Value, String> {
    let progress: ReadingProgress = parse_input(progress_json)?;
    with_storage(root, |storage| storage.upsert_reading_progress(progress))
}

fn data_remove_reading_progress(root: &str, document_id: &str) -> Result<Value, String> {
    with_storage(root, |storage| storage.remove_reading_progress(document_id))
}

fn data_recent_files(root: &str) -> Result<Value, String> {
    with_storage(root, |storage| storage.recent_files())
}

fn data_record_recent(
    root: &str,
    document_id: &str,
    path: &str,
    title: &str,
    now: u64,
) -> Result<Value, String> {
    with_storage(root, |storage| {
        storage.record_recent(document_id, path, title, now)
    })
}

fn data_toggle_recent_pin(root: &str, document_id: &str) -> Result<Value, String> {
    with_storage(root, |storage| storage.toggle_recent_pin(document_id))
}

fn data_remove_recent(root: &str, document_id: &str) -> Result<Value, String> {
    with_storage(root, |storage| storage.remove_recent(document_id))
}

fn data_bookmarks(root: &str) -> Result<Value, String> {
    with_storage(root, |storage| storage.bookmarks())
}

fn data_add_bookmark(root: &str, bookmark_json: &str) -> Result<Value, String> {
    let bookmark: Bookmark = parse_input(bookmark_json)?;
    with_storage(root, |storage| storage.add_bookmark(bookmark))
}

fn data_remove_bookmark(root: &str, bookmark_id: &str) -> Result<Value, String> {
    with_storage(root, |storage| storage.remove_bookmark(bookmark_id))
}

fn data_bookmarks_for_document(root: &str, document_id: &str) -> Result<Value, String> {
    with_storage(root, |storage| storage.bookmarks_for_document(document_id))
}

fn data_update_info(
    release_json: &str,
    current_version: &str,
    platform: &str,
) -> Result<Value, String> {
    let info = litemd_core::check_github_release(release_json, current_version, platform)?;
    serde_json::to_value(info).map_err(|error| error.to_string())
}

fn to_json<T: Serialize + ?Sized>(value: &T) -> Result<String, LiteMdError> {
    serde_json::to_string(value).map_err(invalid_input)
}

fn invalid_input(error: impl std::fmt::Display) -> LiteMdError {
    LiteMdError::InvalidInput(error.to_string())
}

// ---------------------------------------------------------------------------
// Windows / C# 使用的 C ABI。返回值统一为 JSON 信封：
//   {"ok": true, "data": ...} 或 {"ok": false, "error": "..."}
// 调用方用完必须调用 `litemd_free_string` 释放字符串。
// ---------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub extern "C" fn litemd_core_version() -> *mut c_char {
    ffi_envelope(|| Ok(json!(env!("CARGO_PKG_VERSION"))))
}

fn document_handle_ref<'a>(handle: *const DocumentHandle) -> Result<&'a DocumentHandle, String> {
    if handle.is_null() {
        return Err("null document handle".to_string());
    }
    // SAFETY: 调用方保证 handle 来自本库的 litemd_document_open / from_source，
    // 且释放前不会再次释放；这里只读取本次调用期间有效的引用。
    Ok(unsafe { &*handle })
}

fn document_handle_arc(handle: *const DocumentHandle) -> Result<Arc<DocumentHandle>, String> {
    if handle.is_null() {
        return Err("null document handle".to_string());
    }
    // SAFETY: 调用方保证 handle 来自本库且仍有效；先借用再克隆，最后归还原始引用。
    let borrowed = unsafe { Arc::from_raw(handle) };
    let cloned = Arc::clone(&borrowed);
    let _ = Arc::into_raw(borrowed);
    Ok(cloned)
}

#[unsafe(no_mangle)]
/// 打开磁盘文档并返回不透明句柄。
///
/// # Safety
///
/// `document_id`、`path` 必须是以 NUL 结尾的 UTF-8 字符串，`out_handle` 必须是指向可写的句柄指针；
/// 成功时句柄由调用方调用 `litemd_document_free` 释放。
pub unsafe extern "C" fn litemd_document_open(
    document_id: *const c_char,
    path: *const c_char,
    out_handle: *mut *mut DocumentHandle,
) -> *mut c_char {
    ffi_envelope(|| {
        if out_handle.is_null() {
            return Err("null out_handle".to_string());
        }
        // SAFETY: out_handle 由调用方传入，且已确认非空。
        unsafe { *out_handle = std::ptr::null_mut() };
        let document_id = cstr_to_str(document_id)?;
        let path = cstr_to_str(path)?;
        let inner = litemd_document::Document::open(document_id, path)
            .map_err(|error| error.to_string())?;
        let handle = Arc::new(DocumentHandle {
            inner: DocumentInner::Full(Box::new(inner)),
        });
        // SAFETY: Arc::into_raw 的所有权转交给调用方，由 litemd_document_free 回收。
        unsafe { *out_handle = Arc::into_raw(handle) as *mut DocumentHandle };
        Ok(Value::Null)
    })
}

#[unsafe(no_mangle)]
/// 从源文本建立文档索引并返回不透明句柄。
///
/// # Safety
///
/// `document_id`、`source` 必须是以 NUL 结尾的 UTF-8 字符串，`out_handle` 必须是指向可写的句柄指针；
/// 成功时句柄由调用方调用 `litemd_document_free` 释放。
pub unsafe extern "C" fn litemd_document_from_source(
    document_id: *const c_char,
    source: *const c_char,
    out_handle: *mut *mut DocumentHandle,
) -> *mut c_char {
    ffi_envelope(|| {
        if out_handle.is_null() {
            return Err("null out_handle".to_string());
        }
        // SAFETY: out_handle 由调用方传入，且已确认非空。
        unsafe { *out_handle = std::ptr::null_mut() };
        let document_id = cstr_to_str(document_id)?;
        let source = cstr_to_str(source)?;
        let inner = litemd_document::Document::from_source(document_id, source)
            .map_err(|error| error.to_string())?;
        let handle = Arc::new(DocumentHandle {
            inner: DocumentInner::Full(Box::new(inner)),
        });
        // SAFETY: Arc::into_raw 的所有权转交给调用方，由 litemd_document_free 回收。
        unsafe { *out_handle = Arc::into_raw(handle) as *mut DocumentHandle };
        Ok(Value::Null)
    })
}

#[unsafe(no_mangle)]
/// 渐进式打开磁盘文档：首屏立即返回前缀索引，后台补全。
///
/// # Safety
///
/// `document_id`、`path` 必须是以 NUL 结尾的 UTF-8 字符串，`out_handle` 必须是指向可写的句柄指针；
/// 成功时句柄由调用方调用 `litemd_document_free` 释放。
pub unsafe extern "C" fn litemd_document_open_streaming(
    document_id: *const c_char,
    path: *const c_char,
    out_handle: *mut *mut DocumentHandle,
) -> *mut c_char {
    ffi_envelope(|| {
        if out_handle.is_null() {
            return Err("null out_handle".to_string());
        }
        // SAFETY: out_handle 由调用方传入，且已确认非空。
        unsafe { *out_handle = std::ptr::null_mut() };
        let document_id = cstr_to_str(document_id)?;
        let path = cstr_to_str(path)?;
        let inner = litemd_document::StreamingDocument::open(document_id, path)
            .map_err(|error| error.to_string())?;
        let handle = Arc::new(DocumentHandle {
            inner: DocumentInner::Streaming(inner),
        });
        // SAFETY: Arc::into_raw 的所有权转交给调用方，由 litemd_document_free 回收。
        unsafe { *out_handle = Arc::into_raw(handle) as *mut DocumentHandle };
        Ok(Value::Null)
    })
}

#[unsafe(no_mangle)]
/// 从源文本渐进式建立文档索引，返回不透明句柄。
///
/// # Safety
///
/// `document_id`、`source` 必须是以 NUL 结尾的 UTF-8 字符串，`out_handle` 必须是指向可写的句柄指针；
/// 成功时句柄由调用方调用 `litemd_document_free` 释放。
pub unsafe extern "C" fn litemd_document_from_source_streaming(
    document_id: *const c_char,
    source: *const c_char,
    out_handle: *mut *mut DocumentHandle,
) -> *mut c_char {
    ffi_envelope(|| {
        if out_handle.is_null() {
            return Err("null out_handle".to_string());
        }
        // SAFETY: out_handle 由调用方传入，且已确认非空。
        unsafe { *out_handle = std::ptr::null_mut() };
        let document_id = cstr_to_str(document_id)?;
        let source = cstr_to_str(source)?;
        let inner = litemd_document::StreamingDocument::from_source(document_id, source)
            .map_err(|error| error.to_string())?;
        let handle = Arc::new(DocumentHandle {
            inner: DocumentInner::Streaming(inner),
        });
        // SAFETY: Arc::into_raw 的所有权转交给调用方，由 litemd_document_free 回收。
        unsafe { *out_handle = Arc::into_raw(handle) as *mut DocumentHandle };
        Ok(Value::Null)
    })
}

/// 释放文档句柄，空指针安全。
///
/// # Safety
///
/// `handle` 必须是本库返回且尚未释放的句柄，或空指针。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn litemd_document_free(handle: *mut DocumentHandle) {
    if !handle.is_null() {
        // SAFETY: 句柄由 Arc::into_raw 取得，调用方释放一次；空指针已排除。
        unsafe {
            drop(Arc::from_raw(handle));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_info_json(handle: *const DocumentHandle) -> *mut c_char {
    ffi_envelope(|| {
        let handle = document_handle_ref(handle)?;
        Ok(json!({
            "id": handle.id(),
            "path": handle.path().map(|path| path.to_string_lossy().into_owned()),
            "block_count": handle.block_count(),
            "word_count": handle.word_count(),
            "fully_indexed": handle.is_fully_indexed(),
        }))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_meta_from_handle_json(
    handle: *const DocumentHandle,
    path: *const c_char,
    modified_at: u64,
) -> *mut c_char {
    ffi_envelope_json(|| {
        let handle = document_handle_ref(handle)?;
        let path = cstr_to_str(path)?;
        handle
            .meta_json(path.to_string(), modified_at)
            .map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_outline_json(handle: *const DocumentHandle) -> *mut c_char {
    ffi_envelope_json(|| {
        let handle = document_handle_ref(handle)?;
        handle.outline_json().map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_outline_range_json(
    handle: *const DocumentHandle,
    start: u32,
    count: u32,
) -> *mut c_char {
    ffi_envelope_json(|| {
        let handle = document_handle_ref(handle)?;
        handle
            .outline_range_json(start, count)
            .map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_outline_count(handle: *const DocumentHandle) -> u32 {
    document_handle_ref(handle).map_or(0, DocumentHandle::outline_count)
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_outline_section_count(handle: *const DocumentHandle) -> u32 {
    document_handle_ref(handle).map_or(0, DocumentHandle::outline_section_count)
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_outline_section_range_json(
    handle: *const DocumentHandle,
    start: u32,
    count: u32,
) -> *mut c_char {
    ffi_envelope_json(|| {
        let handle = document_handle_ref(handle)?;
        handle
            .outline_section_range_json(start, count)
            .map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_outline_chapter_number(
    handle: *const DocumentHandle,
    index: u32,
) -> u32 {
    document_handle_ref(handle).map_or(0, |handle| handle.outline_chapter_number(index))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_outline_section_chapter_number(
    handle: *const DocumentHandle,
    index: u32,
) -> u32 {
    document_handle_ref(handle).map_or(0, |handle| handle.outline_section_chapter_number(index))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_section_for_block_json(
    handle: *const DocumentHandle,
    block_index: u32,
) -> *mut c_char {
    ffi_envelope_json(|| {
        let handle = document_handle_ref(handle)?;
        handle
            .section_for_block_json(block_index)
            .map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_block_for_anchor_json(
    handle: *const DocumentHandle,
    anchor: *const c_char,
) -> *mut c_char {
    ffi_envelope_json(|| {
        let handle = document_handle_ref(handle)?;
        let anchor = cstr_to_str(anchor)?;
        handle
            .block_for_anchor_json(anchor)
            .map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_blocks_json(
    handle: *const DocumentHandle,
    start: u32,
    count: u32,
) -> *mut c_char {
    ffi_envelope_json(|| {
        let handle = document_handle_ref(handle)?;
        match &handle.inner {
            DocumentInner::Full(document) => document.range_json(start as usize, count as usize),
            DocumentInner::Streaming(document) => {
                serde_json::to_string(&document.blocks_in_range(start as usize, count as usize))
            }
        }
        .map_err(|error| error.to_string())
    })
}

/// 热路径二进制块列表。
///
/// 成功时返回空指针，`out_data`/`out_len` 接收缓冲区和长度；失败时返回 JSON 错误字符串
/// （调用方用 `litemd_free_string` 释放），`out_data` 置空、`out_len` 置 0。
/// 缓冲区必须用 `litemd_free_buffer(ptr, len)` 释放。
///
/// # Safety
///
/// `out_data`、`out_len` 必须是指向可写内存的有效指针；句柄必须由本库返回且尚未释放。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn litemd_document_blocks_binary(
    handle: *const DocumentHandle,
    start: u32,
    count: u32,
    out_data: *mut *mut u8,
    out_len: *mut usize,
) -> *mut c_char {
    ffi_binary_buffer(out_data, out_len, || {
        let handle = document_handle_ref(handle)?;
        let blocks = match &handle.inner {
            DocumentInner::Full(document) => {
                document.blocks_in_range(start as usize, count as usize)
            }
            DocumentInner::Streaming(document) => {
                document.blocks_in_range(start as usize, count as usize)
            }
        };
        litemd_contract::encode_blocks(&blocks).map_err(|error| error.to_string())
    })
}

/// 热路径二进制大纲。
///
/// 成功时返回空指针，`out_data`/`out_len` 接收缓冲区和长度；失败时返回 JSON 错误字符串。
/// 缓冲区必须用 `litemd_free_buffer(ptr, len)` 释放。
///
/// # Safety
///
/// `out_data`、`out_len` 必须是指向可写内存的有效指针；句柄必须由本库返回且尚未释放。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn litemd_document_outline_binary(
    handle: *const DocumentHandle,
    out_data: *mut *mut u8,
    out_len: *mut usize,
) -> *mut c_char {
    ffi_binary_buffer(out_data, out_len, || {
        let handle = document_handle_ref(handle)?;
        let outline = handle.outline_vec();
        litemd_contract::encode_outline(&outline).map_err(|error| error.to_string())
    })
}

/// 释放二进制缓冲区。
///
/// # Safety
///
/// `ptr` 必须由本库的二进制接口通过 `litemd_free_buffer` 对应返回且尚未释放；
/// `len` 必须是返回时指定的长度。`ptr` 为空指针时不做任何事。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn litemd_free_buffer(ptr: *mut u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    // SAFETY: 缓冲区由 Box<[u8]> 通过 Box::into_raw 产生，长度与分配时一致。
    unsafe {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_document_search_json(
    handle: *const DocumentHandle,
    query: *const c_char,
    case_sensitive: i32,
) -> *mut c_char {
    ffi_envelope(|| {
        let handle = document_handle_ref(handle)?;
        let query = cstr_to_str(query)?;
        let matches = handle.search_matches(query, case_sensitive != 0);
        serde_json::to_value(matches).map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
/// 查询渐进式句柄是否已完成后台全量索引；空指针返回 0。
pub extern "C" fn litemd_document_is_fully_indexed(handle: *const DocumentHandle) -> i32 {
    document_handle_ref(handle).is_ok_and(|handle| handle.is_fully_indexed()) as i32
}

/// 启动可取消的增量搜索；成功时 `out_search` 接收句柄，需用 `litemd_search_free` 释放。
///
/// # Safety
///
/// `handle` 必须来自本库且尚未释放；`query` 必须是以 NUL 结尾的 UTF-8 字符串；
/// `out_search` 必须指向可写的句柄指针。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn litemd_document_search_start(
    handle: *const DocumentHandle,
    query: *const c_char,
    case_sensitive: i32,
    out_search: *mut *mut SearchHandle,
) -> *mut c_char {
    ffi_envelope(|| {
        if out_search.is_null() {
            return Err("null out_search".to_string());
        }
        // SAFETY: 已确认 out_search 非空，由调用方提供。
        unsafe { *out_search = std::ptr::null_mut() };
        let document = document_handle_arc(handle)?;
        let query = cstr_to_str(query)?;
        let search = start_search(document, query.to_string(), case_sensitive != 0);
        // SAFETY: Arc::into_raw 所有权转交调用方，由 litemd_search_free 回收。
        unsafe { *out_search = Arc::into_raw(search) as *mut SearchHandle };
        Ok(Value::Null)
    })
}

fn search_handle_ref<'a>(search: *const SearchHandle) -> Result<&'a SearchHandle, String> {
    if search.is_null() {
        return Err("null search handle".to_string());
    }
    // SAFETY: 调用方保证句柄来自本库且释放前保持有效。
    Ok(unsafe { &*search })
}

/// 拉取一批搜索结果（JSON 数组）；`timeout_ms` 为等待首条结果的毫秒数。
///
/// # Safety
///
/// `search` 必须来自 `litemd_document_search_start` 且尚未释放。
#[unsafe(no_mangle)]
pub extern "C" fn litemd_search_next_json(
    search: *const SearchHandle,
    max_results: u32,
    timeout_ms: u32,
) -> *mut c_char {
    ffi_envelope(|| {
        let search = search_handle_ref(search)?;
        serde_json::to_value(search.next_batch(max_results, timeout_ms))
            .map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_search_cancel(search: *const SearchHandle) {
    if let Ok(search) = search_handle_ref(search) {
        search.cancel.store(true, Ordering::Release);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_search_is_done(search: *const SearchHandle) -> i32 {
    search_handle_ref(search).is_ok_and(|search| search.done.load(Ordering::Acquire)) as i32
}

/// 释放搜索句柄（会取消并等待后台线程结束）。
///
/// # Safety
///
/// `search` 必须来自 `litemd_document_search_start` 且只释放一次；空指针安全。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn litemd_search_free(search: *mut SearchHandle) {
    if search.is_null() {
        return;
    }
    // SAFETY: 句柄由 Arc::into_raw 产生，这里归还所有权；Drop 会取消并 join。
    drop(unsafe { Arc::from_raw(search) });
}

/// 启动 Rust 更新下载；成功时 `out_download` 接收句柄，需用 `litemd_update_download_free` 释放。
///
/// `expected_sha256` 可为空指针；`has_expected_size` 非 0 时使用 `expected_size`。
///
/// # Safety
///
/// `url`、`destination` 必须是以 NUL 结尾的 UTF-8 字符串；`expected_sha256` 可为空或
/// 以 NUL 结尾的 UTF-8 字符串；`out_download` 必须指向可写的句柄指针。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn litemd_update_download_start(
    url: *const c_char,
    destination: *const c_char,
    expected_sha256: *const c_char,
    expected_size: u64,
    has_expected_size: i32,
    resume: i32,
    out_download: *mut *mut DownloadHandle,
) -> *mut c_char {
    ffi_envelope(|| {
        if out_download.is_null() {
            return Err("null out_download".to_string());
        }
        // SAFETY: 已确认 out_download 非空，由调用方提供。
        unsafe { *out_download = std::ptr::null_mut() };
        let url = cstr_to_str(url)?;
        let destination = cstr_to_str(destination)?;
        let expected_sha256 = if expected_sha256.is_null() {
            None
        } else {
            Some(cstr_to_str(expected_sha256)?.to_string())
        };
        let options = update_options(
            url.to_string(),
            destination.to_string(),
            expected_sha256,
            (has_expected_size != 0).then_some(expected_size),
            resume != 0,
        );
        let handle = Arc::new(DownloadHandle {
            task: DownloadTask::start(options),
        });
        // SAFETY: Arc::into_raw 所有权转交调用方，由 litemd_update_download_free 回收。
        unsafe { *out_download = Arc::into_raw(handle) as *mut DownloadHandle };
        Ok(Value::Null)
    })
}

fn download_handle_ref<'a>(handle: *const DownloadHandle) -> Result<&'a DownloadHandle, String> {
    if handle.is_null() {
        return Err("null download handle".to_string());
    }
    // SAFETY: 调用方保证句柄来自本库且在释放前保持有效。
    Ok(unsafe { &*handle })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_update_download_status_json(handle: *const DownloadHandle) -> *mut c_char {
    ffi_envelope(|| {
        let handle = download_handle_ref(handle)?;
        serde_json::to_value(handle.task.status()).map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_update_download_cancel(handle: *const DownloadHandle) {
    if let Ok(handle) = download_handle_ref(handle) {
        handle.task.cancel();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_update_download_is_done(handle: *const DownloadHandle) -> i32 {
    download_handle_ref(handle).is_ok_and(|handle| handle.task.is_done()) as i32
}

/// 释放下载句柄；会取消并等待后台线程结束。空指针安全。
///
/// # Safety
///
/// `handle` 必须来自 `litemd_update_download_start` 且只释放一次。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn litemd_update_download_free(handle: *mut DownloadHandle) {
    if handle.is_null() {
        return;
    }
    // SAFETY: 句柄由 Arc::into_raw 产生，这里归还所有权；Drop 会取消并 join。
    drop(unsafe { Arc::from_raw(handle) });
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_preferences_json(root: *const c_char) -> *mut c_char {
    ffi_envelope(|| data_preferences(cstr_to_str(root)?))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_save_preferences_json(
    root: *const c_char,
    preferences_json: *const c_char,
) -> *mut c_char {
    ffi_envelope(|| data_save_preferences(cstr_to_str(root)?, cstr_to_str(preferences_json)?))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_reading_progress_json(root: *const c_char) -> *mut c_char {
    ffi_envelope(|| data_reading_progress(cstr_to_str(root)?))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_save_reading_progress_json(
    root: *const c_char,
    progress_list_json: *const c_char,
) -> *mut c_char {
    ffi_envelope(|| {
        data_save_reading_progress(cstr_to_str(root)?, cstr_to_str(progress_list_json)?)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_upsert_reading_progress_json(
    root: *const c_char,
    progress_json: *const c_char,
) -> *mut c_char {
    ffi_envelope(|| data_upsert_reading_progress(cstr_to_str(root)?, cstr_to_str(progress_json)?))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_remove_reading_progress(
    root: *const c_char,
    document_id: *const c_char,
) -> *mut c_char {
    ffi_envelope(|| data_remove_reading_progress(cstr_to_str(root)?, cstr_to_str(document_id)?))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_recent_files_json(root: *const c_char) -> *mut c_char {
    ffi_envelope(|| data_recent_files(cstr_to_str(root)?))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_record_recent(
    root: *const c_char,
    document_id: *const c_char,
    path: *const c_char,
    title: *const c_char,
    now: u64,
) -> *mut c_char {
    ffi_envelope(|| {
        data_record_recent(
            cstr_to_str(root)?,
            cstr_to_str(document_id)?,
            cstr_to_str(path)?,
            cstr_to_str(title)?,
            now,
        )
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_toggle_recent_pin(
    root: *const c_char,
    document_id: *const c_char,
) -> *mut c_char {
    ffi_envelope(|| data_toggle_recent_pin(cstr_to_str(root)?, cstr_to_str(document_id)?))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_remove_recent(
    root: *const c_char,
    document_id: *const c_char,
) -> *mut c_char {
    ffi_envelope(|| data_remove_recent(cstr_to_str(root)?, cstr_to_str(document_id)?))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_bookmarks_json(root: *const c_char) -> *mut c_char {
    ffi_envelope(|| data_bookmarks(cstr_to_str(root)?))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_add_bookmark_json(
    root: *const c_char,
    bookmark_json: *const c_char,
) -> *mut c_char {
    ffi_envelope(|| data_add_bookmark(cstr_to_str(root)?, cstr_to_str(bookmark_json)?))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_remove_bookmark(
    root: *const c_char,
    bookmark_id: *const c_char,
) -> *mut c_char {
    ffi_envelope(|| data_remove_bookmark(cstr_to_str(root)?, cstr_to_str(bookmark_id)?))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_storage_bookmarks_for_document_json(
    root: *const c_char,
    document_id: *const c_char,
) -> *mut c_char {
    ffi_envelope(|| data_bookmarks_for_document(cstr_to_str(root)?, cstr_to_str(document_id)?))
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_update_info_json(
    release_json: *const c_char,
    current_version: *const c_char,
    platform: *const c_char,
) -> *mut c_char {
    ffi_envelope(|| {
        data_update_info(
            cstr_to_str(release_json)?,
            cstr_to_str(current_version)?,
            cstr_to_str(platform)?,
        )
    })
}

/// 释放本库返回的字符串，空指针安全。
///
/// # Safety
///
/// `ptr` 必须是本库通过 `CString::into_raw` 返回且尚未释放的指针，或空指针。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn litemd_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        // SAFETY: 所有返回指针都由本模块通过 CString::into_raw 产生，且调用方只释放一次。
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}

fn ffi_envelope(body: impl FnOnce() -> Result<Value, String>) -> *mut c_char {
    let envelope = match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(data)) => json!({ "ok": true, "data": data }),
        Ok(Err(error)) => json!({ "ok": false, "error": error }),
        Err(_) => json!({ "ok": false, "error": "panic in native code" }),
    };
    let text = envelope.to_string();
    // CString 会拒绝内部 NUL；JSON 字符串经转义不会含 NUL。
    match CString::new(text) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn ffi_envelope_json(body: impl FnOnce() -> Result<String, String>) -> *mut c_char {
    let text = match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(data)) => format!("{{\"ok\":true,\"data\":{data}}}"),
        Ok(Err(error)) => json!({ "ok": false, "error": error }).to_string(),
        Err(_) => json!({ "ok": false, "error": "panic in native code" }).to_string(),
    };
    // JSON 中的字符串内容已转义，不会在 CString 层面包含内部 NUL。
    match CString::new(text) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn ffi_binary_buffer(
    out_data: *mut *mut u8,
    out_len: *mut usize,
    body: impl FnOnce() -> Result<Vec<u8>, String>,
) -> *mut c_char {
    if out_data.is_null() || out_len.is_null() {
        return ffi_envelope(|| Err("null output pointer".to_string()));
    }
    // SAFETY: 调用方按文档传入有效输出指针。
    unsafe {
        *out_data = std::ptr::null_mut();
        *out_len = 0;
    }
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(bytes)) => {
            let boxed = bytes.into_boxed_slice();
            let len = boxed.len();
            let ptr = Box::into_raw(boxed) as *mut u8;
            // SAFETY: 调用方传入的输出指针已确认非空。
            unsafe {
                *out_data = ptr;
                *out_len = len;
            }
            std::ptr::null_mut()
        }
        Ok(Err(error)) => ffi_envelope(|| Err(error)),
        Err(_) => ffi_envelope(|| Err("panic in native code".to_string())),
    }
}

fn cstr_to_str<'a>(ptr: *const c_char) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Err("null pointer".to_string());
    }
    // SAFETY: 调用方保证指针指向以 NUL 结尾的 UTF-8 字符串。
    let cstr = unsafe { CStr::from_ptr(ptr) };
    cstr.to_str()
        .map_err(|error| format!("invalid UTF-8: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::{CStr, CString};

    fn take_string(ptr: *mut c_char) -> String {
        assert!(!ptr.is_null(), "ffi returned null");
        // SAFETY: 指针由本模块返回，读取后释放一次。
        let text = unsafe { CStr::from_ptr(ptr) }
            .to_str()
            .expect("ffi json should be valid utf-8")
            .to_string();
        unsafe { litemd_free_string(ptr) };
        text
    }

    #[test]
    fn c_abi_parse_and_render() {
        let id = CString::new("doc").unwrap();
        let source = CString::new("# 标题\n\nhello **x**").unwrap();
        let mut handle = std::ptr::null_mut();
        let opened = take_string(unsafe {
            litemd_document_from_source(id.as_ptr(), source.as_ptr(), &mut handle)
        });
        let envelope: Value = serde_json::from_str(&opened).unwrap();
        assert_eq!(envelope["ok"], true);
        assert!(!handle.is_null());
        let outline = take_string(litemd_document_outline_json(handle));
        let outline: Value = serde_json::from_str(&outline).unwrap();
        assert_eq!(outline["ok"], true);
        assert_eq!(outline["data"][0]["anchor"], "标题");
        let rendered = take_string(litemd_document_blocks_json(handle, 0, 1));
        let envelope: Value = serde_json::from_str(&rendered).unwrap();
        assert_eq!(envelope["ok"], true);
        assert_eq!(envelope["data"][0]["type"], "heading");
        unsafe { litemd_document_free(handle) };
    }

    #[test]
    fn c_abi_reports_invalid_input_and_version() {
        let mut handle = std::ptr::null_mut();
        let parsed = take_string(unsafe {
            litemd_document_from_source(std::ptr::null(), std::ptr::null(), &mut handle)
        });
        let envelope: Value = serde_json::from_str(&parsed).unwrap();
        assert_eq!(envelope["ok"], false);
        assert!(envelope["error"].is_string());
        assert!(handle.is_null());

        let version = take_string(litemd_core_version());
        let envelope: Value = serde_json::from_str(&version).unwrap();
        assert_eq!(envelope["ok"], true);
        assert!(envelope["data"].is_string());

        // 空指针释放安全。
        unsafe { litemd_free_string(std::ptr::null_mut()) };
    }

    #[test]
    fn c_abi_search_meta_and_storage_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let root = CString::new(dir.path().to_str().unwrap()).unwrap();
        let id = CString::new("doc").unwrap();
        let path = CString::new("/books/doc.md").unwrap();
        let source = CString::new("# 标题\n\nhello **rust** and RUST").unwrap();
        let mut handle = std::ptr::null_mut();
        let opened = take_string(unsafe {
            litemd_document_from_source(id.as_ptr(), source.as_ptr(), &mut handle)
        });
        let opened: Value = serde_json::from_str(&opened).unwrap();
        assert_eq!(opened["ok"], true);
        let meta = take_string(litemd_document_meta_from_handle_json(
            handle,
            path.as_ptr(),
            123,
        ));
        let meta: Value = serde_json::from_str(&meta).unwrap();
        assert_eq!(meta["ok"], true);
        assert_eq!(meta["data"]["title"], "标题");

        let query = CString::new("rust").unwrap();
        let matches = take_string(litemd_document_search_json(handle, query.as_ptr(), 0));
        let matches: Value = serde_json::from_str(&matches).unwrap();
        assert_eq!(matches["ok"], true);
        assert_eq!(matches["data"].as_array().unwrap().len(), 2);
        unsafe { litemd_document_free(handle) };

        let preferences = CString::new(r#"{"theme":"dark","language":"en"}"#).unwrap();
        let saved = take_string(litemd_storage_save_preferences_json(
            root.as_ptr(),
            preferences.as_ptr(),
        ));
        let saved: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(saved["ok"], true);
        let loaded = take_string(litemd_storage_preferences_json(root.as_ptr()));
        let loaded: Value = serde_json::from_str(&loaded).unwrap();
        assert_eq!(loaded["data"]["theme"], "dark");

        let recent = take_string(litemd_storage_record_recent(
            root.as_ptr(),
            id.as_ptr(),
            path.as_ptr(),
            CString::new("标题").unwrap().as_ptr(),
            456,
        ));
        let recent: Value = serde_json::from_str(&recent).unwrap();
        assert_eq!(recent["ok"], true);
        assert_eq!(recent["data"]["document_id"], "doc");
        let pinned = take_string(litemd_storage_toggle_recent_pin(root.as_ptr(), id.as_ptr()));
        let pinned: Value = serde_json::from_str(&pinned).unwrap();
        assert_eq!(pinned["data"], true);
    }

    #[test]
    fn document_handle_fetches_blocks_and_searches_lazily() {
        let source = "# 标题\n\n正文 **rust** 和 RUST\n\n- 列表 rust\n";
        let handle = document_from_source("doc".to_string(), source.to_string()).unwrap();
        assert_eq!(handle.block_count(), 3);
        let outline: Value = serde_json::from_str(&handle.outline_json().unwrap()).unwrap();
        assert_eq!(outline[0]["anchor"], "标题");
        let blocks: Value = serde_json::from_str(&handle.blocks_json(1, 1).unwrap()).unwrap();
        assert_eq!(blocks[0]["type"], "paragraph");
        let matches: Value =
            serde_json::from_str(&handle.search_json("rust".to_string(), false).unwrap()).unwrap();
        assert_eq!(matches.as_array().unwrap().len(), 3);
        assert_eq!(matches[0]["block_index"], 1);
    }

    #[test]
    fn document_handle_binary_matches_json() {
        let source = "# 标题\n\n正文 **rust**\n\n- 列表\n";
        let handle = document_from_source("doc".to_string(), source.to_string()).unwrap();
        let blocks = litemd_contract::decode_blocks(&handle.blocks_binary(0, 3).unwrap()).unwrap();
        assert_eq!(blocks.len(), 3);
        assert!(matches!(
            &blocks[0],
            litemd_core::Block::Heading { anchor, .. } if anchor == "标题"
        ));
        let outline = litemd_contract::decode_outline(&handle.outline_binary().unwrap()).unwrap();
        assert_eq!(outline.len(), 1);
        assert_eq!(outline[0].anchor, "标题");
    }

    #[test]
    fn streaming_handle_completes_background_index() {
        let mut source = String::from("# 标题\n\n");
        while source.len() < 128 * 1024 {
            source.push_str("## 小节\n\n正文内容。\n\n");
        }
        let handle = document_from_source_streaming("doc".to_string(), source.clone()).unwrap();
        assert!(handle.block_count() > 0);
        let expected = document_from_source("doc".to_string(), source).unwrap();
        let start = std::time::Instant::now();
        while !handle.is_fully_indexed() {
            assert!(
                start.elapsed() < std::time::Duration::from_secs(10),
                "background index timeout"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(handle.block_count(), expected.block_count());
        assert_eq!(
            handle.blocks_binary(0, handle.block_count()).unwrap(),
            expected.blocks_binary(0, expected.block_count()).unwrap()
        );
        assert_eq!(
            handle.outline_binary().unwrap(),
            expected.outline_binary().unwrap()
        );
    }

    #[test]
    fn c_abi_incremental_search_streams_and_completes() {
        let source = (0..64)
            .map(|index| format!("paragraph {index} with rust keyword"))
            .collect::<Vec<_>>()
            .join("\n\n");
        let document = document_from_source("doc".to_string(), source).unwrap();
        let handle = Arc::into_raw(Arc::clone(&document));
        let query = CString::new("rust").unwrap();
        let mut search: *mut SearchHandle = std::ptr::null_mut();
        let started = take_string(unsafe {
            litemd_document_search_start(handle, query.as_ptr(), 0, &mut search)
        });
        let started: Value = serde_json::from_str(&started).unwrap();
        assert_eq!(started["ok"], true);
        let mut total = 0usize;
        loop {
            let batch = take_string(litemd_search_next_json(search, 8, 100));
            let batch: Value = serde_json::from_str(&batch).unwrap();
            assert_eq!(batch["ok"], true);
            let count = batch["data"].as_array().unwrap().len();
            total += count;
            if count == 0 && litemd_search_is_done(search) != 0 {
                break;
            }
        }
        assert_eq!(total, 64);
        unsafe { litemd_search_free(search) };
        // 归还测试中为调用借用而持有的 Arc 引用。
        unsafe { drop(Arc::from_raw(handle)) };
    }

    #[test]
    fn c_abi_document_handle_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.md");
        std::fs::write(&file, "# 标题\n\nbody **rust**\n").unwrap();
        let id = CString::new("doc").unwrap();
        let path = CString::new(file.to_str().unwrap()).unwrap();
        let mut handle: *mut DocumentHandle = std::ptr::null_mut();
        let result =
            take_string(unsafe { litemd_document_open(id.as_ptr(), path.as_ptr(), &mut handle) });
        let envelope: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(envelope["ok"], true);
        assert!(!handle.is_null());

        let info = take_string(litemd_document_info_json(handle));
        let info: Value = serde_json::from_str(&info).unwrap();
        assert_eq!(info["data"]["block_count"], 2);

        let meta_path = CString::new("/case/doc.md").unwrap();
        let meta = take_string(litemd_document_meta_from_handle_json(
            handle,
            meta_path.as_ptr(),
            42,
        ));
        let meta: Value = serde_json::from_str(&meta).unwrap();
        assert_eq!(meta["data"]["title"], "标题");
        assert_eq!(meta["data"]["size"], 24);
        assert_eq!(meta["data"]["modified_at"], 42);

        let blocks = take_string(litemd_document_blocks_json(handle, 0, 1));
        let blocks: Value = serde_json::from_str(&blocks).unwrap();
        assert_eq!(blocks["data"][0]["type"], "heading");

        let query = CString::new("rust").unwrap();
        let matches = take_string(litemd_document_search_json(handle, query.as_ptr(), 0));
        let matches: Value = serde_json::from_str(&matches).unwrap();
        assert_eq!(matches["data"].as_array().unwrap().len(), 1);

        unsafe { litemd_document_free(handle) };
        // 空指针安全；无效句柄返回错误而不是崩溃。
        unsafe { litemd_document_free(std::ptr::null_mut()) };
        let error = take_string(litemd_document_info_json(std::ptr::null()));
        let error: Value = serde_json::from_str(&error).unwrap();
        assert_eq!(error["ok"], false);
    }

    #[test]
    fn c_abi_binary_document_roundtrip() {
        let source = CString::new("# 标题\n\nhello **binary**\n").unwrap();
        let id = CString::new("doc").unwrap();
        let mut handle: *mut DocumentHandle = std::ptr::null_mut();
        let result = take_string(unsafe {
            litemd_document_from_source(id.as_ptr(), source.as_ptr(), &mut handle)
        });
        let envelope: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(envelope["ok"], true);

        let mut data: *mut u8 = std::ptr::null_mut();
        let mut len = 0usize;
        let error = unsafe { litemd_document_blocks_binary(handle, 0, 2, &mut data, &mut len) };
        assert!(
            error.is_null(),
            "binary call should not return error pointer"
        );
        assert!(!data.is_null());
        // SAFETY: data/len 由上面的调用返回，在释放前有效。
        let bytes = unsafe { std::slice::from_raw_parts(data, len) };
        let blocks = litemd_contract::decode_blocks(bytes).unwrap();
        assert_eq!(blocks.len(), 2);
        unsafe { litemd_free_buffer(data, len) };

        let mut outline_data: *mut u8 = std::ptr::null_mut();
        let mut outline_len = 0usize;
        let error =
            unsafe { litemd_document_outline_binary(handle, &mut outline_data, &mut outline_len) };
        assert!(error.is_null());
        // SAFETY: 同上，缓冲区由接口返回。
        let bytes = unsafe { std::slice::from_raw_parts(outline_data, outline_len) };
        assert_eq!(litemd_contract::decode_outline(bytes).unwrap().len(), 1);
        unsafe { litemd_free_buffer(outline_data, outline_len) };

        let mut null_data: *mut u8 = std::ptr::dangling_mut::<u8>();
        let mut null_len = 99usize;
        let error = unsafe {
            litemd_document_blocks_binary(std::ptr::null(), 0, 1, &mut null_data, &mut null_len)
        };
        assert!(!error.is_null());
        assert!(null_data.is_null());
        assert_eq!(null_len, 0);
        let error = take_string(error);
        let envelope: Value = serde_json::from_str(&error).unwrap();
        assert_eq!(envelope["ok"], false);

        unsafe { litemd_document_free(handle) };
        unsafe { litemd_free_buffer(std::ptr::null_mut(), 0) };
    }

    #[test]
    fn uniffi_storage_and_transfer_smoke() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().to_string();
        let preferences: Preferences =
            serde_json::from_str(&storage_preferences_json(root.clone()).unwrap()).unwrap();
        assert_eq!(preferences, Preferences::default());

        let bookmark = Bookmark::new("doc", Some("sec".to_string()), 12.0, "Sec", 1);
        let saved =
            storage_add_bookmark_json(root.clone(), serde_json::to_string(&bookmark).unwrap())
                .unwrap();
        let saved: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(saved["title"], "Sec");
        assert_eq!(
            serde_json::from_str::<Vec<Bookmark>>(
                &storage_bookmarks_for_document_json(root.clone(), "doc".to_string()).unwrap()
            )
            .unwrap()
            .len(),
            1
        );

        let service = TransferService::new();
        let inbox = dir.path().join("inbox");
        let url = service
            .start(inbox.to_string_lossy().to_string(), 0)
            .unwrap();
        assert!(url.starts_with("http://"));
        assert!(service.url().is_some());
        assert_eq!(service.received_json().unwrap(), "[]");
        assert!(
            service
                .start(inbox.to_string_lossy().to_string(), 0)
                .is_err()
        );
        service.stop();
        assert!(service.url().is_none());
    }

    fn write_completed_update_part(destination: &std::path::Path, data: &[u8], url: &str) {
        let mut part = destination.as_os_str().to_os_string();
        part.push(".part");
        std::fs::write(std::path::PathBuf::from(&part), data).unwrap();
        let mut meta = destination.as_os_str().to_os_string();
        meta.push(".part.meta");
        let metadata = json!({
            "url": url,
            "etag": serde_json::Value::Null,
            "total": data.len() as u64,
        });
        std::fs::write(std::path::PathBuf::from(&meta), metadata.to_string()).unwrap();
    }

    #[test]
    fn update_download_uniffi_completes_verified_partial() {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("LiteMD.dmg");
        let data = b"update payload ".repeat(1000);
        let url = "http://127.0.0.1:1/unused";
        write_completed_update_part(&destination, &data, url);
        let handle = update_download_start(
            url.to_string(),
            destination.to_string_lossy().to_string(),
            None,
            Some(data.len() as u64),
            true,
        );
        let start = std::time::Instant::now();
        while !handle.is_done() {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "update download timeout"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        let status: Value = serde_json::from_str(&handle.status_json().unwrap()).unwrap();
        assert_eq!(status["state"], "completed", "{status}");
        assert_eq!(status["downloaded"], data.len() as u64);
        assert_eq!(std::fs::read(&destination).unwrap(), data);
    }

    #[test]
    fn c_abi_update_download_roundtrip_and_invalid_handles() {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("LiteMD.dmg");
        let data = b"csharp update payload ".repeat(1000);
        let url = "http://127.0.0.1:1/unused";
        write_completed_update_part(&destination, &data, url);
        let url = CString::new(url).unwrap();
        let destination_text = CString::new(destination.to_string_lossy().as_ref()).unwrap();
        let mut handle: *mut DownloadHandle = std::ptr::null_mut();
        let started = take_string(unsafe {
            litemd_update_download_start(
                url.as_ptr(),
                destination_text.as_ptr(),
                std::ptr::null(),
                data.len() as u64,
                1,
                1,
                &mut handle,
            )
        });
        let started: Value = serde_json::from_str(&started).unwrap();
        assert_eq!(started["ok"], true, "{started}");
        assert!(!handle.is_null());

        let start = std::time::Instant::now();
        while litemd_update_download_is_done(handle) == 0 {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "update download timeout"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        let status = take_string(litemd_update_download_status_json(handle));
        let status: Value = serde_json::from_str(&status).unwrap();
        assert_eq!(status["ok"], true, "{status}");
        assert_eq!(status["data"]["state"], "completed");
        assert_eq!(status["data"]["downloaded"], data.len() as u64);
        assert_eq!(std::fs::read(&destination).unwrap(), data);

        unsafe { litemd_update_download_free(handle) };
        unsafe { litemd_update_download_free(std::ptr::null_mut()) };
        let error = take_string(litemd_update_download_status_json(std::ptr::null()));
        let error: Value = serde_json::from_str(&error).unwrap();
        assert_eq!(error["ok"], false);

        let error = take_string(unsafe {
            litemd_update_download_start(
                url.as_ptr(),
                destination_text.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                std::ptr::null_mut(),
            )
        });
        let error: Value = serde_json::from_str(&error).unwrap();
        assert_eq!(error["ok"], false);
    }

    #[test]
    fn layout_handle_roundtrip() {
        let handle = layout_new(3, 24.0).unwrap();
        assert_eq!(handle.block_count(), 3);
        assert_eq!(handle.total_height(), 72.0);
        handle.set_heights(0, vec![10.0, 20.0]).unwrap();
        assert_eq!(handle.total_height(), 54.0);
        assert_eq!(handle.height(1), Some(20.0));
        assert_eq!(handle.block_at_offset(15.0), Some(1));
        assert_eq!(handle.anchor_offset(1, 100.0, 0.5), Some(0.0));

        let range: Value =
            serde_json::from_str(&handle.visible_range_json(0.0, 30.0).unwrap()).unwrap();
        assert_eq!(range["start"], 0);
        assert_eq!(range["end"], 2);
        let offset: Value = serde_json::from_str(&handle.block_offset_json(1).unwrap()).unwrap();
        assert_eq!(offset["top"], 10.0);
        assert_eq!(offset["bottom"], 30.0);

        handle.resize(4).unwrap();
        assert_eq!(handle.block_count(), 4);
        assert_eq!(handle.total_height(), 78.0);
        assert!(handle.set_height(9, 10.0).is_err());
    }

    #[test]
    fn c_abi_layout_roundtrip_and_invalid_handles() {
        let mut handle: *mut LayoutHandle = std::ptr::null_mut();
        let created = take_string(unsafe { litemd_layout_new(3, 24.0, &mut handle) });
        let created: Value = serde_json::from_str(&created).unwrap();
        assert_eq!(created["ok"], true, "{created}");
        assert!(!handle.is_null());

        let info = take_string(litemd_layout_info_json(handle));
        let info: Value = serde_json::from_str(&info).unwrap();
        assert_eq!(info["ok"], true);
        assert_eq!(info["data"]["block_count"], 3);
        assert_eq!(info["data"]["total_height"], 72.0);

        let heights = CString::new("[10.0,20.0]").unwrap();
        let set = take_string(litemd_layout_set_heights_json(handle, 0, heights.as_ptr()));
        let set: Value = serde_json::from_str(&set).unwrap();
        assert_eq!(set["ok"], true, "{set}");

        let visible = take_string(litemd_layout_visible_range_json(handle, 0.0, 30.0));
        let visible: Value = serde_json::from_str(&visible).unwrap();
        assert_eq!(visible["ok"], true);
        assert_eq!(visible["data"]["start"], 0);
        assert_eq!(visible["data"]["end"], 2);

        unsafe { litemd_layout_free(handle) };
        unsafe { litemd_layout_free(std::ptr::null_mut()) };
        let error = take_string(litemd_layout_info_json(std::ptr::null()));
        let error: Value = serde_json::from_str(&error).unwrap();
        assert_eq!(error["ok"], false);
    }
}
