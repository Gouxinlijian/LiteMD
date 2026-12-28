//! LiteMD 领域核心：文档模型、Markdown 解析与渲染模型、大纲、搜索、进度与书签。
//!
//! 本 crate 不依赖任何平台 UI 或 FFI，可单独测试。

pub mod bookmarks;
pub mod document;
pub mod markdown;
pub mod model;
pub mod preferences;
pub mod reading;
pub mod recent;
pub mod search;
pub mod text;
pub mod update;

pub use bookmarks::{Bookmark, Bookmarks};
pub use document::{DocumentMeta, build_document_meta, content_hash, document_title, now_millis};
pub use markdown::{parse_markdown, slugify};
pub use model::{Alignment, Block, Inline, ListItem, OutlineItem, RenderDocument};
pub use preferences::{Language, Preferences, Theme};
pub use reading::{ReadingProgress, ReadingProgressList, ResolvedPosition};
pub use recent::{RECENT_LIMIT, RecentFile, RecentFiles};
pub use search::{SearchMatch, search_block, search_document};
pub use text::{block_plain_text, inline_plain_text};
pub use update::{
    ReleaseAsset, ReleaseInfo, UpdateInfo, check_github_release, is_newer_version,
    parse_github_release, select_asset,
};
