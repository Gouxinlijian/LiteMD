//! LiteMD 对外 FFI 层：为 Swift、Kotlin、C# 壳提供统一接口。
//!
//! M1 阶段以 JSON 字符串承载 `RenderDocument`：Swift / Kotlin 走 UniFFI，
//! C# 走下方的 C ABI（P/Invoke），避免依赖滞后的社区 C# 绑定生成器；
//! M2 再评估是否升级为强类型 Record/Enum。

use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};

use litemd_core::RenderDocument;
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
pub fn parse_markdown_json(document_id: String, source: String) -> Result<String, LiteMdError> {
    let document = litemd_core::parse_markdown(document_id, &source);
    to_json(&document)
}

#[uniffi::export]
pub fn render_blocks_json(
    document_json: String,
    start: u32,
    count: u32,
) -> Result<String, LiteMdError> {
    let document: RenderDocument =
        serde_json::from_str(&document_json).map_err(invalid_input)?;
    to_json(&document.blocks_in_range(start as usize, count as usize))
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<String, LiteMdError> {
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

#[unsafe(no_mangle)]
pub extern "C" fn litemd_parse_markdown_json(
    document_id: *const c_char,
    source: *const c_char,
) -> *mut c_char {
    ffi_envelope(|| {
        let document_id = cstr_to_str(document_id)?;
        let source = cstr_to_str(source)?;
        let document = litemd_core::parse_markdown(document_id, source);
        serde_json::to_value(&document).map_err(|error| error.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn litemd_render_blocks_json(
    document_json: *const c_char,
    start: u32,
    count: u32,
) -> *mut c_char {
    ffi_envelope(|| {
        let document_json = cstr_to_str(document_json)?;
        let document: RenderDocument =
            serde_json::from_str(document_json).map_err(|error| error.to_string())?;
        let blocks = document.blocks_in_range(start as usize, count as usize);
        serde_json::to_value(&blocks).map_err(|error| error.to_string())
    })
}

/// 释放本库返回的字符串，空指针安全。
#[unsafe(no_mangle)]
pub extern "C" fn litemd_free_string(ptr: *mut c_char) {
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
        litemd_free_string(ptr);
        text
    }

    #[test]
    fn c_abi_parse_and_render() {
        let id = CString::new("doc").unwrap();
        let source = CString::new("# 标题\n\nhello **x**").unwrap();
        let parsed = take_string(litemd_parse_markdown_json(id.as_ptr(), source.as_ptr()));
        let envelope: Value = serde_json::from_str(&parsed).unwrap();
        assert_eq!(envelope["ok"], true);
        assert_eq!(envelope["data"]["outline"][0]["anchor"], "标题");

        let document_json = serde_json::to_string(&envelope["data"]).unwrap();
        let document_c = CString::new(document_json).unwrap();
        let rendered = take_string(litemd_render_blocks_json(document_c.as_ptr(), 0, 1));
        let envelope: Value = serde_json::from_str(&rendered).unwrap();
        assert_eq!(envelope["ok"], true);
        assert_eq!(envelope["data"][0]["type"], "heading");
    }

    #[test]
    fn c_abi_reports_invalid_input_and_version() {
        let parsed = take_string(litemd_parse_markdown_json(
            std::ptr::null(),
            std::ptr::null(),
        ));
        let envelope: Value = serde_json::from_str(&parsed).unwrap();
        assert_eq!(envelope["ok"], false);
        assert!(envelope["error"].is_string());

        let version = take_string(litemd_core_version());
        let envelope: Value = serde_json::from_str(&version).unwrap();
        assert_eq!(envelope["ok"], true);
        assert!(envelope["data"].is_string());

        // 空指针释放安全。
        litemd_free_string(std::ptr::null_mut());
    }
}
