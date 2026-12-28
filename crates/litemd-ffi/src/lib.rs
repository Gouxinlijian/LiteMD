//! LiteMD 对外 FFI 层：为 Swift、Kotlin、C# 壳提供统一接口。
//!
//! M1 阶段以 JSON 字符串承载 `RenderDocument`，先验证 UniFFI 绑定链路；
//! M2 再评估是否升级为强类型 Record/Enum。

use litemd_core::RenderDocument;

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
