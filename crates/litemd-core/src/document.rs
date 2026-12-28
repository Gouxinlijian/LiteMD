//! 文档元数据：标题、大小、修改时间与内容哈希。

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::markdown::parse_markdown;
use crate::model::{Block, RenderDocument};
use crate::text::inline_plain_text;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentMeta {
    pub id: String,
    pub path: String,
    pub title: String,
    pub size: u64,
    pub modified_at: u64,
    pub content_hash: String,
}

/// 当前 Unix 毫秒时间戳。
pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// SHA-256 十六进制摘要，用于判断文件是否被外部修改。
pub fn content_hash(source: &str) -> String {
    let digest = Sha256::digest(source.as_bytes());
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

/// 取文档中第一个非空标题；没有标题时用文件名（不含扩展名）兜底。
pub fn document_title(document: &RenderDocument, fallback: &str) -> String {
    for block in &document.blocks {
        if let Block::Heading { inlines, .. } = block {
            let title = inline_plain_text(inlines);
            let trimmed = title.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    fallback.to_string()
}

pub fn build_document_meta(
    document_id: impl Into<String>,
    path: impl Into<String>,
    source: &str,
    modified_at: u64,
) -> DocumentMeta {
    let id = document_id.into();
    let path = path.into();
    let document = parse_markdown(id.clone(), source);
    let fallback = Path::new(&path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("untitled")
        .to_string();
    DocumentMeta {
        id,
        path,
        title: document_title(&document, &fallback),
        size: source.len() as u64,
        modified_at,
        content_hash: content_hash(source),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_is_stable_sha256_hex() {
        let hash = content_hash("hello");
        assert_eq!(hash.len(), 64);
        assert_eq!(
            hash,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        assert_ne!(hash, content_hash("hello "));
    }

    #[test]
    fn metadata_prefers_first_heading_and_falls_back_to_file_stem() {
        let source = "## Hello **world**\n\nbody";
        let meta = build_document_meta("doc-1", "/books/notes.md", source, 42);
        assert_eq!(meta.id, "doc-1");
        assert_eq!(meta.path, "/books/notes.md");
        assert_eq!(meta.title, "Hello world");
        assert_eq!(meta.size, source.len() as u64);
        assert_eq!(meta.modified_at, 42);

        let meta = build_document_meta("doc-2", "/books/notes.md", "just text", 7);
        assert_eq!(meta.title, "notes");
        assert_eq!(meta.content_hash, content_hash("just text"));
    }
}
