//! LiteMD 领域核心：文档模型、Markdown 解析与渲染模型、大纲、搜索、进度与书签。
//!
//! 本 crate 不依赖任何平台 UI 或 FFI，可单独测试。

pub mod markdown;
pub mod model;

pub use markdown::parse_markdown;
pub use model::{Block, Inline, ListItem, OutlineItem, RenderDocument};
