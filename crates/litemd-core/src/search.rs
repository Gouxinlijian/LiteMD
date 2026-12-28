//! 文档内全文搜索：按块定位命中区间。

use serde::{Deserialize, Serialize};

use crate::model::RenderDocument;
use crate::text::block_plain_text;

/// 一处命中。`start` / `end` 为块纯文本内的 UTF-8 字节偏移。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchMatch {
    pub block_index: usize,
    pub start: usize,
    pub end: usize,
}

/// 在渲染文档的纯文本中搜索，返回按文档顺序排列的非重叠命中。
pub fn search_document(
    document: &RenderDocument,
    query: &str,
    case_sensitive: bool,
) -> Vec<SearchMatch> {
    if query.is_empty() {
        return Vec::new();
    }
    let mut matches = Vec::new();
    for (block_index, block) in document.blocks.iter().enumerate() {
        matches.extend(search_block(block_index, block, query, case_sensitive));
    }
    matches
}

/// 在单个渲染块的纯文本中搜索，结果使用该块在文档中的索引。
///
/// 供按需解析文档块的调用方逐个块搜索，避免构造整篇 `RenderDocument`。
pub fn search_block(
    block_index: usize,
    block: &crate::model::Block,
    query: &str,
    case_sensitive: bool,
) -> Vec<SearchMatch> {
    let text = block_plain_text(block);
    find_matches(&text, query, case_sensitive)
        .into_iter()
        .map(|(start, end)| SearchMatch {
            block_index,
            start,
            end,
        })
        .collect()
}

fn find_matches(haystack: &str, needle: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    if case_sensitive {
        return haystack
            .match_indices(needle)
            .map(|(start, matched)| (start, start + matched.len()))
            .collect();
    }
    let lowered_needle = needle.to_lowercase();
    if lowered_needle.is_empty() {
        return Vec::new();
    }
    let (lowered_haystack, offset_map) = lowercase_with_map(haystack);
    lowered_haystack
        .match_indices(&lowered_needle)
        .filter_map(|(start, matched)| {
            let lower_end = start + matched.len();
            let original_start = *offset_map.get(start)?;
            let original_end = *offset_map.get(lower_end)?;
            (original_start < original_end).then_some((original_start, original_end))
        })
        .collect()
}

/// 小写化文本，并把每个小写字节映射回原始字符串的字节偏移（末尾追加原长度哨兵）。
fn lowercase_with_map(text: &str) -> (String, Vec<usize>) {
    let mut lowered = String::with_capacity(text.len());
    let mut map = Vec::with_capacity(text.len() + 1);
    for (original_offset, ch) in text.char_indices() {
        let lowered_char: String = ch.to_lowercase().collect();
        for _ in lowered_char.bytes() {
            map.push(original_offset);
        }
        lowered.push_str(&lowered_char);
    }
    map.push(text.len());
    (lowered, map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_markdown;

    #[test]
    fn finds_matches_across_blocks_with_byte_offsets() {
        let document = parse_markdown(
            "doc",
            "# Rust Guide\n\nLearn **rust** and RUST.\n\n- rust in list\n",
        );
        let matches = search_document(&document, "rust", false);
        assert_eq!(matches.len(), 4);
        assert_eq!(matches[0].block_index, 0);
        assert_eq!((matches[0].start, matches[0].end), (0, 4));
        assert_eq!(matches[1].block_index, 1);
        assert_eq!(matches[2].block_index, 1);
        assert_eq!(matches[3].block_index, 2);

        let first = &document.blocks[1];
        let text = block_plain_text(first);
        assert_eq!(&text[matches[1].start..matches[1].end], "rust");
        assert_eq!(&text[matches[2].start..matches[2].end], "RUST");
    }

    #[test]
    fn case_sensitive_and_empty_queries() {
        let document = parse_markdown("doc", "Rust rust RUST");
        assert_eq!(search_document(&document, "Rust", true).len(), 1);
        assert_eq!(search_document(&document, "Rust", false).len(), 3);
        assert!(search_document(&document, "", false).is_empty());
    }

    #[test]
    fn maps_offsets_for_non_ascii_case_folding() {
        let document = parse_markdown("doc", "Äpfel und äpfel");
        let matches = search_document(&document, "äPFEL", false);
        assert_eq!(matches.len(), 2);
        let text = block_plain_text(&document.blocks[0]);
        assert_eq!(&text[matches[0].start..matches[0].end], "Äpfel");
        assert_eq!(&text[matches[1].start..matches[1].end], "äpfel");
    }
}
