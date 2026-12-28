//! 文档层：对 Markdown 文件做内存映射与块范围索引，按需解析可见块。
//!
//! 文档打开阶段只建立字节范围和轻量大纲，不构造整篇渲染模型；
//! 平台端按块区间取回需要展示的内容。

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, Instant};

use litemd_core::{
    Block, DocumentMeta, Inline, ListItem, OutlineItem, RenderDocument, content_hash,
    parse_markdown, slugify,
};
use memmap2::Mmap;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

const OPTIONS: Options = Options::ENABLE_STRIKETHROUGH
    .union(Options::ENABLE_TASKLISTS)
    .union(Options::ENABLE_TABLES);

/// 首屏前缀索引预算：打开时只解析这一小段，其余在后台补全。
const PREVIEW_BYTES: usize = 64 * 1024;

/// 单次交给 pulldown-cmark 的解析窗口。解析器会为整段输入建立事件树，
/// 窗口太大会让额外常驻内存随文档线性增长；大文档改为分窗口解析。
const PARSER_WINDOW_BYTES: usize = 256 * 1024;

/// 不大不小的文档仍走一次整篇解析，保持逐字节一致的旧行为。
const SINGLE_PARSE_LIMIT: usize = 4 * 1024 * 1024;

/// 打开文档时的错误。
#[derive(Debug)]
pub enum DocumentError {
    Io(io::Error),
    NotUtf8,
    TooLarge,
}

impl std::fmt::Display for DocumentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "cannot open document: {error}"),
            Self::NotUtf8 => write!(f, "document is not valid UTF-8"),
            Self::TooLarge => write!(f, "document exceeds the 4 GiB index limit"),
        }
    }
}

impl std::error::Error for DocumentError {}

enum Backing {
    Mmap { _file: File, map: Mmap },
    Owned(Vec<u8>),
}

impl Backing {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Mmap { map, .. } => map,
            Self::Owned(bytes) => bytes,
        }
    }
}

fn document_meta(
    id: &str,
    path: String,
    source: &str,
    outline_title: Option<&str>,
    modified_at: u64,
    content_hash: String,
) -> DocumentMeta {
    let fallback = Path::new(&path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("untitled")
        .to_string();
    DocumentMeta {
        id: id.to_string(),
        path,
        title: outline_title
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .unwrap_or(&fallback)
            .to_string(),
        size: source.len() as u64,
        modified_at,
        content_hash,
    }
}

#[derive(Clone)]
struct SourceStats {
    word_count: usize,
    content_hash: String,
}

fn compute_source_stats(source: &str) -> SourceStats {
    SourceStats {
        word_count: source.chars().filter(|ch| !ch.is_whitespace()).count(),
        content_hash: content_hash(source),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    Heading(u8),
    Paragraph,
    CodeBlock,
    List,
    BlockQuote,
    Table,
    Html,
    Rule,
}

/// 一个顶层块在源文件中的字节范围。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockSpan {
    pub start: u32,
    pub end: u32,
    pub kind: BlockKind,
}

impl BlockSpan {
    pub fn is_toc(&self, source: &str) -> bool {
        matches!(self.kind, BlockKind::Paragraph)
            && source[self.start as usize..self.end as usize]
                .trim()
                .eq_ignore_ascii_case("[toc]")
    }
}

/// 紧凑大纲条目：标题文本统一放进一个字符串缓冲区，避免大文档为每个标题
/// 分配两个 String。锚点后缀在解析单块时按需生成。
#[derive(Debug, Clone, Copy)]
struct OutlineRef {
    title_start: u32,
    title_len: u32,
    suffix: u32,
    /// 标题所在的顶层块索引，用于按块二分定位所属小节与锚点跳转。
    block_index: u32,
}

struct OutlineStorage {
    refs: Vec<OutlineRef>,
    levels: Vec<u8>,
    titles: String,
    sections_present: OnceLock<bool>,
    section_total: OnceLock<usize>,
    section_chapters: OnceLock<Vec<u32>>,
}

impl OutlineStorage {
    fn new() -> Self {
        Self {
            refs: Vec::new(),
            levels: Vec::new(),
            titles: String::new(),
            sections_present: OnceLock::new(),
            section_total: OnceLock::new(),
            section_chapters: OnceLock::new(),
        }
    }

    fn len(&self) -> usize {
        self.refs.len()
    }

    fn push(&mut self, level: u8, title: &str, suffix: u32, block_index: u32) {
        let start = self.titles.len() as u32;
        self.titles.push_str(title);
        self.levels.push(level);
        self.refs.push(OutlineRef {
            title_start: start,
            title_len: title.len() as u32,
            suffix,
            block_index,
        });
        self.invalidate_section_cache();
    }

    fn invalidate_section_cache(&mut self) {
        self.sections_present = OnceLock::new();
        self.section_total = OnceLock::new();
        self.section_chapters = OnceLock::new();
    }

    fn has_sections(&self) -> bool {
        *self
            .sections_present
            .get_or_init(|| self.levels.iter().any(|&level| level >= 2))
    }

    fn title(&self, entry: &OutlineRef) -> &str {
        let start = entry.title_start as usize;
        let end = start + entry.title_len as usize;
        &self.titles[start..end]
    }

    fn anchor(&self, index: usize) -> Option<String> {
        let entry = self.refs.get(index)?;
        let base = slugify(self.title(entry));
        if entry.suffix == 0 {
            Some(base)
        } else {
            Some(format!("{base}-{}", entry.suffix))
        }
    }

    fn index_for_block(&self, block_index: usize) -> Option<usize> {
        self.refs
            .binary_search_by_key(&(block_index as u32), |entry| entry.block_index)
            .ok()
    }

    fn item(&self, index: usize) -> Option<OutlineItem> {
        let entry = self.refs.get(index)?;
        Some(OutlineItem {
            level: *self.levels.get(index)?,
            anchor: self.anchor(index)?,
            title: self.title(entry).to_string(),
        })
    }

    fn entry(&self, index: usize) -> Option<(u8, &str)> {
        let entry = self.refs.get(index)?;
        Some((*self.levels.get(index)?, self.title(entry)))
    }

    /// 返回包含指定块的最近标题（按大纲块索引二分）。
    fn section_for_block(&self, block_index: usize) -> Option<OutlineItem> {
        let index = self
            .refs
            .partition_point(|entry| entry.block_index as usize <= block_index);
        index.checked_sub(1).and_then(|entry| self.item(entry))
    }

    /// 按锚点查找标题所在块；仅在大纲上顺序扫描，不解析正文。
    fn block_for_anchor(&self, anchor: &str) -> Option<usize> {
        (0..self.refs.len()).find_map(|index| {
            let item = self.item(index)?;
            (item.anchor == anchor).then_some(self.refs[index].block_index as usize)
        })
    }

    fn snapshot(&self) -> Vec<OutlineItem> {
        (0..self.refs.len())
            .filter_map(|index| self.item(index))
            .collect()
    }

    fn range(&self, start: usize, count: usize) -> Vec<OutlineItem> {
        let end = start.saturating_add(count).min(self.refs.len());
        (start.min(end)..end)
            .filter_map(|index| self.item(index))
            .collect()
    }

    fn range_json(&self, start: usize, count: usize) -> Result<String, serde_json::Error> {
        let end = start.saturating_add(count).min(self.refs.len());
        let start = start.min(end);
        let mut out = String::from("[");
        for index in start..end {
            if index > start {
                out.push(',');
            }
            if let Some(item) = self.item(index) {
                out.push_str(&serde_json::to_string(&item)?);
            }
        }
        out.push(']');
        Ok(out)
    }

    /// 目录侧栏只展示二级及以下标题；若文档没有二级标题则回退到全部标题，
    /// 与既有平台端过滤规则保持完全一致。
    fn section_count(&self) -> usize {
        *self.section_total.get_or_init(|| {
            if self.has_sections() {
                self.levels.iter().filter(|&&level| level >= 2).count()
            } else {
                self.refs.len()
            }
        })
    }

    fn section_range(&self, start: usize, count: usize) -> Vec<OutlineItem> {
        if self.has_sections() {
            self.levels
                .iter()
                .enumerate()
                .filter(|&(_, &level)| level >= 2)
                .skip(start)
                .take(count)
                .filter_map(|(index, _)| self.item(index))
                .collect()
        } else {
            self.range(start, count)
        }
    }

    fn section_range_json(&self, start: usize, count: usize) -> Result<String, serde_json::Error> {
        let mut out = String::from("[");
        let mut written = 0usize;
        let has_sections = self.has_sections();
        let indices: Vec<usize> = if has_sections {
            self.levels
                .iter()
                .enumerate()
                .filter(|&(_, &level)| level >= 2)
                .skip(start)
                .take(count)
                .map(|(index, _)| index)
                .collect()
        } else {
            let end = start.saturating_add(count).min(self.refs.len());
            (start.min(end)..end).collect()
        };
        for index in indices {
            if written > 0 {
                out.push(',');
            }
            if let Some(item) = self.item(index) {
                out.push_str(&serde_json::to_string(&item)?);
                written += 1;
            }
        }
        out.push(']');
        Ok(out)
    }

    fn chapter_number(&self, index: usize) -> usize {
        self.levels
            .iter()
            .take(index.saturating_add(1).min(self.levels.len()))
            .filter(|&&level| level == 2)
            .count()
    }

    fn section_chapter_number(&self, index: usize) -> usize {
        let prefix = self.section_chapters.get_or_init(|| {
            let has_sections = self.has_sections();
            let mut prefix = Vec::with_capacity(self.section_count());
            let mut chapters = 0u32;
            for &level in &self.levels {
                if has_sections && level < 2 {
                    continue;
                }
                if level == 2 {
                    chapters += 1;
                }
                prefix.push(chapters);
            }
            prefix
        });
        prefix.get(index).copied().unwrap_or(0) as usize
    }

    fn truncate(&mut self, len: usize) {
        self.refs.truncate(len);
        self.levels.truncate(len);
        let end = self
            .refs
            .last()
            .map(|entry| entry.title_start as usize + entry.title_len as usize)
            .unwrap_or(0);
        self.titles.truncate(end);
        self.invalidate_section_cache();
    }

    fn truncate_after_block(&mut self, block_count: usize) {
        let keep = self
            .refs
            .partition_point(|entry| (entry.block_index as usize) < block_count);
        self.truncate(keep);
    }
}

fn outline_base_hash(base: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in base.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// 返回包含指定块的最近标题（搜索结果的“所在小节”）。
fn outline_for_block(outline: &OutlineStorage, block_index: usize) -> Option<OutlineItem> {
    outline.section_for_block(block_index)
}

/// 已打开文档：持有文件映射与块索引。
pub struct Document {
    id: String,
    path: Option<PathBuf>,
    backing: Backing,
    spans: Vec<BlockSpan>,
    outline: OutlineStorage,
    outline_cache: OnceLock<Vec<OutlineItem>>,
    word_count_cache: OnceLock<usize>,
    content_hash_cache: OnceLock<String>,
    reference_definitions: String,
}

impl Document {
    /// 打开磁盘上的 Markdown 文件并建立索引。
    pub fn open(id: impl Into<String>, path: impl AsRef<Path>) -> Result<Self, DocumentError> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path).map_err(DocumentError::Io)?;
        // SAFETY: 文件映射只读；映射的生命周期由 Document 持有，文件内容变更时的
        // 跨进程可见性由操作系统保证；文档编辑冲突由上层重新打开处理。
        let map = unsafe { Mmap::map(&file) }.map_err(DocumentError::Io)?;
        Self::from_backing(id.into(), Some(path), Backing::Mmap { _file: file, map })
    }

    /// 从内存源文本建立索引（用于分享导入、测试与未落盘内容）。
    pub fn from_source(
        id: impl Into<String>,
        source: impl Into<String>,
    ) -> Result<Self, DocumentError> {
        Self::from_backing(id.into(), None, Backing::Owned(source.into().into_bytes()))
    }

    fn from_backing(
        id: String,
        path: Option<PathBuf>,
        backing: Backing,
    ) -> Result<Self, DocumentError> {
        if backing.bytes().len() > u32::MAX as usize {
            return Err(DocumentError::TooLarge);
        }
        let source = std::str::from_utf8(backing.bytes()).map_err(|_| DocumentError::NotUtf8)?;
        let IndexData {
            spans,
            outline,
            reference_definitions,
        } = build_index(source);
        Ok(Self {
            id,
            path,
            backing,
            spans,
            outline,
            outline_cache: OnceLock::new(),
            word_count_cache: OnceLock::new(),
            content_hash_cache: OnceLock::new(),
            reference_definitions,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// 源字节长度。
    pub fn len(&self) -> usize {
        self.backing.bytes().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 非空白字符数，供平台端保持现有字数显示语义而无需保留整篇源码。
    pub fn word_count(&self) -> usize {
        *self.word_count_cache.get_or_init(|| {
            self.source()
                .chars()
                .filter(|ch| !ch.is_whitespace())
                .count()
        })
    }

    /// UTF-8 已在校验阶段确认。
    fn source(&self) -> &str {
        // SAFETY: `from_backing` 仅在整段字节通过 UTF-8 校验后构造 Document，
        // 且 `Backing` 创建后不可变；这里复用该不变量，避免每次取块都重复校验整篇文档。
        unsafe { std::str::from_utf8_unchecked(self.backing.bytes()) }
    }

    pub fn block_count(&self) -> usize {
        self.spans.len()
    }

    pub fn outline(&self) -> &[OutlineItem] {
        self.outline_cache.get_or_init(|| self.outline.snapshot())
    }

    pub fn outline_count(&self) -> usize {
        self.outline.len()
    }

    pub fn outline_section_count(&self) -> usize {
        self.outline.section_count()
    }

    pub fn outline_section_range(&self, start: usize, count: usize) -> Vec<OutlineItem> {
        self.outline.section_range(start, count)
    }

    pub fn outline_section_range_json(
        &self,
        start: usize,
        count: usize,
    ) -> Result<String, serde_json::Error> {
        self.outline.section_range_json(start, count)
    }

    pub fn outline_chapter_number(&self, index: usize) -> usize {
        self.outline.chapter_number(index)
    }

    pub fn outline_section_chapter_number(&self, index: usize) -> usize {
        self.outline.section_chapter_number(index)
    }

    /// 基于已映射的文件内容生成元数据，避免平台端再次读入整篇源码。
    pub fn meta(&self, path: impl Into<String>, modified_at: u64) -> DocumentMeta {
        let path = path.into();
        let title = self.outline.item(0).map(|item| item.title);
        let hash = self
            .content_hash_cache
            .get_or_init(|| content_hash(self.source()));
        document_meta(
            &self.id,
            path,
            self.source(),
            title.as_deref(),
            modified_at,
            hash.clone(),
        )
    }

    pub fn outline_range(&self, start: usize, count: usize) -> Vec<OutlineItem> {
        self.outline.range(start, count)
    }

    pub fn outline_range_json(
        &self,
        start: usize,
        count: usize,
    ) -> Result<String, serde_json::Error> {
        self.outline.range_json(start, count)
    }

    /// 返回指定块所属的最近标题；无标题时返回 `None`。
    pub fn section_for_block(&self, block_index: usize) -> Option<OutlineItem> {
        outline_for_block(&self.outline, block_index)
    }

    /// 按标题锚点定位所在顶层块，供平台虚拟列表跳转。
    pub fn block_for_anchor(&self, anchor: &str) -> Option<usize> {
        self.outline.block_for_anchor(anchor)
    }

    pub fn spans(&self) -> &[BlockSpan] {
        &self.spans
    }

    /// 解析并返回单个块。
    pub fn block(&self, index: usize) -> Option<Block> {
        self.spans
            .get(index)
            .map(|span| self.parse_span(index, *span))
    }

    /// 解析并返回块区间；只解析该区间内的文本。
    pub fn blocks_in_range(&self, start: usize, count: usize) -> Vec<Block> {
        let end = start.saturating_add(count).min(self.spans.len());
        (start.min(end)..end)
            .map(|index| self.parse_span(index, self.spans[index]))
            .collect()
    }

    /// 解析整篇文档（兼容旧路径；平台端应使用块区间接口）。
    pub fn to_render_document(&self) -> RenderDocument {
        RenderDocument {
            id: self.id.clone(),
            blocks: self.blocks_in_range(0, self.spans.len()),
            outline: self.outline.snapshot(),
        }
    }

    /// 逐块按需解析并搜索，避免构造整篇渲染模型。
    pub fn search(&self, query: &str, case_sensitive: bool) -> Vec<litemd_core::SearchMatch> {
        let cancel = AtomicBool::new(false);
        let mut matches = Vec::new();
        self.search_cancellable(query, case_sensitive, &cancel, |item| {
            matches.push(item);
            true
        });
        matches
    }

    /// 逐块搜索并允许取消/提前停止；返回 `false` 表示被取消或回调要求停止。
    pub fn search_cancellable(
        &self,
        query: &str,
        case_sensitive: bool,
        cancel: &AtomicBool,
        mut on_match: impl FnMut(litemd_core::SearchMatch) -> bool,
    ) -> bool {
        if query.is_empty() {
            return true;
        }
        for (index, span) in self.spans.iter().enumerate() {
            if index & 63 == 0 && cancel.load(Ordering::Acquire) {
                return false;
            }
            let block = self.parse_span(index, *span);
            for item in litemd_core::search_block(index, &block, query, case_sensitive) {
                if cancel.load(Ordering::Acquire) || !on_match(item) {
                    return false;
                }
            }
        }
        !cancel.load(Ordering::Acquire)
    }

    /// 把块区间解析成旧 JSON 接口使用的 RenderDocument 片段。
    pub fn range_json(&self, start: usize, count: usize) -> Result<String, serde_json::Error> {
        let blocks = self.blocks_in_range(start, count);
        serde_json::to_string(&blocks)
    }

    fn parse_span(&self, index: usize, span: BlockSpan) -> Block {
        parse_span(
            &self.id,
            self.source(),
            index,
            span,
            &self.outline,
            &self.reference_definitions,
        )
    }
}

struct IndexData {
    spans: Vec<BlockSpan>,
    outline: OutlineStorage,
    reference_definitions: String,
}

fn build_index(source: &str) -> IndexData {
    if source.len() <= SINGLE_PARSE_LIMIT {
        return build_index_single(source, true);
    }
    build_index_chunked(source)
}

fn build_index_single(source: &str, resolve_anchors: bool) -> IndexData {
    let mut spans = Vec::new();
    let mut outline = OutlineStorage::new();
    let mut slug_counts: HashMap<u64, u32> = HashMap::new();
    let mut depth = 0usize;
    let mut open: Option<(usize, BlockKind)> = None;
    let mut heading_capture: Option<(u8, String)> = None;
    let parser = Parser::new_ext(source, OPTIONS);
    let definitions = parser
        .reference_definitions()
        .iter()
        .filter_map(|(_, definition)| source.get(definition.span.clone()))
        .map(str::trim)
        .filter(|definition| !definition.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let reference_definitions = if definitions.is_empty() {
        String::new()
    } else {
        format!("{definitions}\n\n")
    };
    for (event, range) in parser.into_offset_iter() {
        match event {
            Event::Start(tag) => {
                let kind = block_kind(&tag);
                if depth == 0 {
                    if let Some(kind) = kind {
                        open = Some((range.start, kind));
                        if let BlockKind::Heading(level) = kind {
                            heading_capture = Some((level, String::new()));
                        }
                    }
                }
                depth += 1;
            }
            Event::End(tag) => {
                if depth == 1
                    && matches!(tag, TagEnd::Heading(_))
                    && let Some((level, title)) = heading_capture.take()
                {
                    let suffix = if resolve_anchors {
                        let base = slugify(&title);
                        let count = slug_counts.entry(outline_base_hash(&base)).or_insert(0);
                        let suffix = *count;
                        *count += 1;
                        suffix
                    } else {
                        0
                    };
                    outline.push(level, &title, suffix, spans.len() as u32);
                }
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    if let (Some((start, kind)), Some(())) = (open.take(), block_kind_end(&tag)) {
                        spans.push(BlockSpan {
                            start: start as u32,
                            end: range.end as u32,
                            kind,
                        });
                    }
                }
            }
            Event::Rule if depth == 0 => spans.push(BlockSpan {
                start: range.start as u32,
                end: range.end as u32,
                kind: BlockKind::Rule,
            }),
            Event::Text(text) => {
                if let Some((_, title)) = heading_capture.as_mut() {
                    title.push_str(&text);
                }
            }
            Event::Code(text) => {
                if let Some((_, title)) = heading_capture.as_mut() {
                    title.push_str(&text);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some((_, title)) = heading_capture.as_mut() {
                    title.push(' ');
                }
            }
            _ => {}
        }
    }
    IndexData {
        spans,
        outline,
        reference_definitions,
    }
}

/// 大文档分窗口解析：只提交完整落在窗口内的顶层块，最后一块若碰到窗口末尾
/// 就留到下一个窗口从它自己的起点重新解析，避免切断代码块/列表/表格。
fn build_index_chunked(source: &str) -> IndexData {
    let mut spans: Vec<BlockSpan> = Vec::new();
    let mut outline = OutlineStorage::new();
    let mut slug_counts: HashMap<u64, u32> = HashMap::new();
    let mut pos = 0usize;
    let mut window = PARSER_WINDOW_BYTES;
    while pos < source.len() {
        let mut end = pos.saturating_add(window).min(source.len());
        while end < source.len() && !source.is_char_boundary(end) {
            end += 1;
        }
        let chunk = &source[pos..end];
        let local = build_index_single(chunk, false);
        if local.spans.is_empty() {
            if end >= source.len() {
                break;
            }
            pos = end;
            window = PARSER_WINDOW_BYTES;
            continue;
        }
        let mut commit = local.spans.len();
        if end < source.len() {
            let last = local.spans[local.spans.len() - 1];
            if last.end as usize >= chunk.len() {
                commit = commit.saturating_sub(1);
            }
        }
        if commit == 0 {
            if end >= source.len() {
                commit = local.spans.len();
            } else {
                window = window.saturating_mul(2);
                continue;
            }
        }
        let next_pos = if commit < local.spans.len() {
            pos + local.spans[commit].start as usize
        } else {
            end
        };
        for (local_index, mut span) in local.spans.into_iter().take(commit).enumerate() {
            span.start += pos as u32;
            span.end += pos as u32;
            if let Some(outline_index) = local.outline.index_for_block(local_index) {
                if let Some((level, title)) = local.outline.entry(outline_index) {
                    let base = slugify(title);
                    let count = slug_counts.entry(outline_base_hash(&base)).or_insert(0);
                    let suffix = *count;
                    *count += 1;
                    outline.push(level, title, suffix, spans.len() as u32);
                }
            }
            spans.push(span);
        }
        pos = next_pos;
        window = PARSER_WINDOW_BYTES;
    }
    IndexData {
        spans,
        outline,
        reference_definitions: collect_reference_definitions(source),
    }
}

/// 大文档分窗口解析时链接引用定义可能位于别的窗口，逐行扫描顶层定义行。
fn collect_reference_definitions(source: &str) -> String {
    let mut definitions = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for line in source.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        let leading = content.len() - content.trim_start_matches(' ').len();
        let stripped = &content[leading..];
        if leading <= 3 {
            let mut chars = stripped.chars();
            if let Some(ch) = chars.next() {
                if ch == '`' || ch == '~' {
                    let run = stripped.chars().take_while(|c| *c == ch).count();
                    if fence.is_none() && run >= 3 {
                        fence = Some((ch, run));
                        continue;
                    }
                    if let Some((open_ch, open_run)) = fence {
                        if ch == open_ch && run >= open_run && stripped[run..].trim().is_empty() {
                            fence = None;
                            continue;
                        }
                    }
                }
            }
        }
        if fence.is_some() || leading != 0 || !stripped.starts_with('[') {
            continue;
        }
        if let Some(colon) = stripped.find("]:") {
            if colon < 2 || stripped[2..colon].trim().is_empty() {
                continue;
            }
            if !stripped[colon + 2..].trim().is_empty() {
                definitions.push(stripped.trim().to_string());
            }
        }
    }
    if definitions.is_empty() {
        String::new()
    } else {
        format!("{}\n\n", definitions.join("\n"))
    }
}

fn trim_incomplete(data: &mut IndexData) {
    data.spans.pop();
    data.outline.truncate_after_block(data.spans.len());
}

fn parse_span(
    id: &str,
    source: &str,
    block_index: usize,
    span: BlockSpan,
    outline: &OutlineStorage,
    reference_definitions: &str,
) -> Block {
    if span.is_toc(source) {
        return toc_block(outline);
    }
    let slice = &source[span.start as usize..span.end as usize];
    let mut input = String::with_capacity(reference_definitions.len() + slice.len());
    input.push_str(reference_definitions);
    input.push_str(slice);
    let mut parsed = parse_markdown(id.to_string(), &input);
    if let Some(outline_index) = outline.index_for_block(block_index) {
        if let Some(Block::Heading { anchor, .. }) = parsed.blocks.first_mut() {
            if let Some(value) = outline.anchor(outline_index) {
                *anchor = value;
            }
        }
    }
    if parsed.blocks.len() == 1 {
        parsed.blocks.remove(0)
    } else {
        // 索引阶段按顶层块切分，正常情况下应恰好一个；异常输入回退为整段文本。
        Block::Paragraph {
            inlines: vec![Inline::Text {
                text: slice.to_string(),
            }],
        }
    }
}

fn toc_block(outline: &OutlineStorage) -> Block {
    Block::List {
        ordered: false,
        start: None,
        items: (0..outline.len())
            .filter_map(|index| outline.item(index))
            .map(|item| ListItem {
                checked: None,
                blocks: vec![Block::Paragraph {
                    inlines: vec![Inline::Link {
                        url: format!("#{}", item.anchor),
                        title: None,
                        children: vec![Inline::Text {
                            text: item.title.clone(),
                        }],
                    }],
                }],
            })
            .collect(),
    }
}

/// 渐进式文档：打开时只建立首屏前缀索引，后台线程补全整篇索引。
///
/// 首屏查询始终立即可用；后台完成后自动切换到完整索引，调用方可用
/// [`StreamingDocument::is_fully_indexed`] 或 [`StreamingDocument::wait_for_index`]
/// 观察状态。导航/搜索在补全前只覆盖已索引部分。
pub struct StreamingDocument {
    id: String,
    path: Option<PathBuf>,
    backing: Arc<Backing>,
    state: Arc<RwLock<Arc<IndexData>>>,
    stats: Arc<OnceLock<SourceStats>>,
    done: Arc<AtomicBool>,
}

impl StreamingDocument {
    pub fn open(id: impl Into<String>, path: impl AsRef<Path>) -> Result<Self, DocumentError> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path).map_err(DocumentError::Io)?;
        // SAFETY: 同 Document::open，只读映射由 Arc<Backing> 持有。
        let map = unsafe { Mmap::map(&file) }.map_err(DocumentError::Io)?;
        Self::from_backing(
            id.into(),
            Some(path),
            Arc::new(Backing::Mmap { _file: file, map }),
        )
    }

    pub fn from_source(
        id: impl Into<String>,
        source: impl Into<String>,
    ) -> Result<Self, DocumentError> {
        Self::from_backing(
            id.into(),
            None,
            Arc::new(Backing::Owned(source.into().into_bytes())),
        )
    }

    fn from_backing(
        id: String,
        path: Option<PathBuf>,
        backing: Arc<Backing>,
    ) -> Result<Self, DocumentError> {
        if backing.bytes().len() > u32::MAX as usize {
            return Err(DocumentError::TooLarge);
        }
        let source = std::str::from_utf8(backing.bytes()).map_err(|_| DocumentError::NotUtf8)?;
        let (initial, done) = if source.len() <= PREVIEW_BYTES {
            (build_index(source), true)
        } else {
            let mut end = PREVIEW_BYTES;
            while end > 0 && !source.is_char_boundary(end) {
                end -= 1;
            }
            let mut preview = build_index(&source[..end]);
            trim_incomplete(&mut preview);
            (preview, false)
        };
        let state = Arc::new(RwLock::new(Arc::new(initial)));
        let stats = Arc::new(OnceLock::new());
        if done {
            let _ = stats.set(compute_source_stats(source));
        }
        let done_flag = Arc::new(AtomicBool::new(done));
        if !done {
            let backing = Arc::clone(&backing);
            let state = Arc::clone(&state);
            let stats = Arc::clone(&stats);
            let done_flag = Arc::clone(&done_flag);
            let _ = std::thread::spawn(move || {
                // 构造前已校验整篇 UTF-8；Backing 不可变。
                let source = std::str::from_utf8(backing.bytes()).expect("validated utf-8");
                let data = build_index(source);
                let computed = compute_source_stats(source);
                *state.write().unwrap_or_else(|error| error.into_inner()) = Arc::new(data);
                let _ = stats.set(computed);
                done_flag.store(true, Ordering::Release);
            });
        }
        Ok(Self {
            id,
            path,
            backing,
            state,
            stats,
            done: done_flag,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn len(&self) -> usize {
        self.backing.bytes().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn is_fully_indexed(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }

    /// 非空白字符数，供平台端保持现有字数显示语义而无需保留整篇源码。
    /// 后台统计完成前返回 0，调用方在 `is_fully_indexed` 后应刷新。
    pub fn word_count(&self) -> usize {
        self.stats.get().map_or(0, |stats| stats.word_count)
    }

    /// 等待后台补全结束，返回是否在超时前完成。
    pub fn wait_for_index(&self, timeout: Duration) -> bool {
        let start = Instant::now();
        while !self.is_fully_indexed() {
            if start.elapsed() >= timeout {
                return false;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        true
    }

    fn source(&self) -> &str {
        // SAFETY: 构造时整段字节已通过 UTF-8 校验，Backing 创建后不可变。
        unsafe { std::str::from_utf8_unchecked(self.backing.bytes()) }
    }

    pub fn block_count(&self) -> usize {
        self.state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .spans
            .len()
    }

    pub fn outline_snapshot(&self) -> Vec<OutlineItem> {
        self.state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .outline
            .snapshot()
    }

    pub fn outline_count(&self) -> usize {
        self.state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .outline
            .len()
    }

    pub fn outline_section_count(&self) -> usize {
        self.state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .outline
            .section_count()
    }

    pub fn outline_section_range(&self, start: usize, count: usize) -> Vec<OutlineItem> {
        self.state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .outline
            .section_range(start, count)
    }

    pub fn outline_section_range_json(
        &self,
        start: usize,
        count: usize,
    ) -> Result<String, serde_json::Error> {
        self.state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .outline
            .section_range_json(start, count)
    }

    pub fn outline_chapter_number(&self, index: usize) -> usize {
        self.state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .outline
            .chapter_number(index)
    }

    pub fn outline_section_chapter_number(&self, index: usize) -> usize {
        self.state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .outline
            .section_chapter_number(index)
    }

    /// 基于后台索引当前快照生成元数据；标题取当前大纲的首个标题。
    pub fn meta(&self, path: impl Into<String>, modified_at: u64) -> DocumentMeta {
        let path = path.into();
        let title = self
            .state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .outline
            .item(0)
            .map(|item| item.title);
        let hash = self
            .stats
            .get()
            .map(|stats| stats.content_hash.clone())
            .unwrap_or_default();
        document_meta(
            &self.id,
            path,
            self.source(),
            title.as_deref(),
            modified_at,
            hash,
        )
    }

    pub fn outline_range(&self, start: usize, count: usize) -> Vec<OutlineItem> {
        self.state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .outline
            .range(start, count)
    }

    pub fn outline_range_json(
        &self,
        start: usize,
        count: usize,
    ) -> Result<String, serde_json::Error> {
        self.state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .outline
            .range_json(start, count)
    }

    pub fn section_for_block(&self, block_index: usize) -> Option<OutlineItem> {
        let state = self.state.read().unwrap_or_else(|error| error.into_inner());
        outline_for_block(&state.outline, block_index)
    }

    pub fn block_for_anchor(&self, anchor: &str) -> Option<usize> {
        let state = self.state.read().unwrap_or_else(|error| error.into_inner());
        state.outline.block_for_anchor(anchor)
    }

    pub fn spans_snapshot(&self) -> Vec<BlockSpan> {
        self.state
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .spans
            .clone()
    }

    pub fn block(&self, index: usize) -> Option<Block> {
        let state = self.state.read().ok()?;
        let span = *state.spans.get(index)?;
        Some(parse_span(
            &self.id,
            self.source(),
            index,
            span,
            &state.outline,
            &state.reference_definitions,
        ))
    }

    pub fn blocks_in_range(&self, start: usize, count: usize) -> Vec<Block> {
        let state = self.state.read().unwrap_or_else(|error| error.into_inner());
        let end = start.saturating_add(count).min(state.spans.len());
        (start.min(end)..end)
            .map(|index| {
                parse_span(
                    &self.id,
                    self.source(),
                    index,
                    state.spans[index],
                    &state.outline,
                    &state.reference_definitions,
                )
            })
            .collect()
    }

    pub fn to_render_document(&self) -> RenderDocument {
        let state = self.state.read().unwrap_or_else(|error| error.into_inner());
        RenderDocument {
            id: self.id.clone(),
            blocks: (0..state.spans.len())
                .map(|index| {
                    parse_span(
                        &self.id,
                        self.source(),
                        index,
                        state.spans[index],
                        &state.outline,
                        &state.reference_definitions,
                    )
                })
                .collect(),
            outline: state.outline.snapshot(),
        }
    }

    pub fn search(&self, query: &str, case_sensitive: bool) -> Vec<litemd_core::SearchMatch> {
        let cancel = AtomicBool::new(false);
        let mut matches = Vec::new();
        self.search_cancellable(query, case_sensitive, &cancel, |item| {
            matches.push(item);
            true
        });
        matches
    }

    /// 对当前索引快照逐块搜索；索引补全后新搜索自动获得完整结果。
    pub fn search_cancellable(
        &self,
        query: &str,
        case_sensitive: bool,
        cancel: &AtomicBool,
        mut on_match: impl FnMut(litemd_core::SearchMatch) -> bool,
    ) -> bool {
        if query.is_empty() {
            return true;
        }
        let state = {
            let guard = self.state.read().unwrap_or_else(|error| error.into_inner());
            Arc::clone(&guard)
        };
        for (index, span) in state.spans.iter().enumerate() {
            if index & 63 == 0 && cancel.load(Ordering::Acquire) {
                return false;
            }
            let block = parse_span(
                &self.id,
                self.source(),
                index,
                *span,
                &state.outline,
                &state.reference_definitions,
            );
            for item in litemd_core::search_block(index, &block, query, case_sensitive) {
                if cancel.load(Ordering::Acquire) || !on_match(item) {
                    return false;
                }
            }
        }
        !cancel.load(Ordering::Acquire)
    }
}

fn block_kind(tag: &Tag<'_>) -> Option<BlockKind> {
    match tag {
        Tag::Heading { level, .. } => Some(BlockKind::Heading(*level as u8)),
        Tag::Paragraph => Some(BlockKind::Paragraph),
        Tag::CodeBlock(_) => Some(BlockKind::CodeBlock),
        Tag::List(_) => Some(BlockKind::List),
        Tag::BlockQuote(_) => Some(BlockKind::BlockQuote),
        Tag::Table(_) => Some(BlockKind::Table),
        Tag::HtmlBlock => Some(BlockKind::Html),
        _ => None,
    }
}

fn block_kind_end(tag: &TagEnd) -> Option<()> {
    match tag {
        TagEnd::Heading(_)
        | TagEnd::Paragraph
        | TagEnd::CodeBlock
        | TagEnd::List(_)
        | TagEnd::BlockQuote(_)
        | TagEnd::Table
        | TagEnd::HtmlBlock => Some(()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "# A\n\nfirst **bold**\n\n- one\n- two\n\n[TOC]\n\n## B\n";

    #[test]
    fn opens_from_source_and_ranges_match_core() {
        let doc = Document::from_source("doc", SOURCE).unwrap();
        let core = parse_markdown("doc", SOURCE);
        assert_eq!(doc.block_count(), core.blocks.len());
        assert_eq!(doc.outline(), core.outline.as_slice());
        assert_eq!(doc.blocks_in_range(0, doc.block_count()), core.blocks);
    }

    #[test]
    fn outline_range_json_matches_full_outline() {
        let source = "# A\n\n## B\n\n## B\n\n### `Code` 标题\n";
        let doc = Document::from_source("doc", source).unwrap();
        let full = doc.outline_range_json(0, usize::MAX).unwrap();
        let expected = serde_json::to_string(doc.outline()).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&full).unwrap(),
            serde_json::from_str::<serde_json::Value>(&expected).unwrap()
        );
        assert_eq!(
            doc.outline_range_json(1, 1).unwrap(),
            serde_json::to_string(&doc.outline_range(1, 1)).unwrap()
        );
        assert_eq!(doc.outline_range_json(99, 5).unwrap(), "[]");
    }

    #[test]
    fn outline_sections_and_chapters_match_shell_rules() {
        let source = "# A\n\n## B\n\n### C\n\n## D\n\n### E\n";
        let doc = Document::from_source("doc", source).unwrap();
        assert_eq!(doc.outline_count(), 5);
        assert_eq!(doc.outline_section_count(), 4);
        let sections = doc.outline_section_range(1, 2);
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].anchor, "c");
        assert_eq!(sections[1].anchor, "d");
        assert_eq!(
            doc.outline_section_range_json(1, 2).unwrap(),
            serde_json::to_string(&sections).unwrap()
        );
        let chapters: Vec<_> = (0..5)
            .map(|index| doc.outline_chapter_number(index))
            .collect();
        assert_eq!(chapters, vec![0, 1, 1, 2, 2]);
        let section_chapters: Vec<_> = (0..4)
            .map(|index| doc.outline_section_chapter_number(index))
            .collect();
        assert_eq!(section_chapters, vec![1, 1, 2, 2]);

        let fallback = Document::from_source("fallback", "# A\n\nplain\n").unwrap();
        assert_eq!(fallback.outline_section_count(), 1);
        assert_eq!(fallback.outline_section_range(0, 2)[0].anchor, "a");
        assert_eq!(
            fallback.outline_section_range_json(0, usize::MAX).unwrap(),
            serde_json::to_string(fallback.outline()).unwrap()
        );
    }

    #[test]
    fn opens_memory_mapped_file() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        std::io::Write::write_all(&mut file, SOURCE.as_bytes()).unwrap();
        let doc = Document::open("file", file.path()).unwrap();
        assert_eq!(doc.len(), SOURCE.len());
        assert_eq!(doc.path(), Some(file.path()));
        assert_eq!(
            doc.block(0),
            parse_markdown("file", "# A\n").blocks.into_iter().next()
        );
    }

    #[test]
    fn streaming_document_finishes_with_full_index() {
        let mut source = String::from("# 标题\n\n");
        while source.len() < PREVIEW_BYTES * 3 {
            source
                .push_str("## 小节\n\n正文 **加粗** 与 [链接](https://example.com)\n\n- 项目\n\n");
        }
        let expected = Document::from_source("doc", source.clone()).unwrap();
        let stream = StreamingDocument::from_source("doc", source).unwrap();
        assert!(stream.block_count() > 0);
        assert!(stream.wait_for_index(Duration::from_secs(10)));
        assert!(stream.is_fully_indexed());
        assert_eq!(stream.block_count(), expected.block_count());
        assert_eq!(stream.outline_snapshot(), expected.outline().to_vec());
        assert_eq!(
            stream.blocks_in_range(0, stream.block_count()),
            expected.blocks_in_range(0, expected.block_count())
        );
    }

    #[test]
    fn streaming_document_publishes_source_stats_with_index() {
        let mut source = String::from("# 标题\n\n");
        while source.len() < PREVIEW_BYTES * 2 {
            source.push_str("## 小节\n\n正文内容。\n\n");
        }
        let expected_words = source.chars().filter(|ch| !ch.is_whitespace()).count();
        let expected_hash = content_hash(&source);
        let stream = StreamingDocument::from_source("doc", source).unwrap();
        assert!(stream.wait_for_index(Duration::from_secs(10)));
        assert_eq!(stream.word_count(), expected_words);
        let meta = stream.meta("doc.md", 123);
        assert_eq!(meta.content_hash, expected_hash);
        assert_eq!(meta.modified_at, 123);
    }

    #[test]
    fn streaming_preview_is_a_stable_prefix() {
        let mut source = String::from("# 标题\n\n");
        while source.len() < PREVIEW_BYTES + 100 {
            source.push_str("## 小节\n\n正文内容。\n\n");
        }
        let full = Document::from_source("doc", source.clone()).unwrap();
        let stream = StreamingDocument::from_source("doc", source).unwrap();
        let preview_count = stream.block_count();
        assert!(preview_count > 0 && preview_count <= full.block_count());
        assert_eq!(
            stream.blocks_in_range(0, preview_count),
            full.blocks_in_range(0, preview_count)
        );
        assert!(stream.wait_for_index(Duration::from_secs(10)));
        assert_eq!(stream.block_count(), full.block_count());
    }

    #[test]
    fn search_cancellable_stops_on_request() {
        let source = "needle\n\nneedle\n\nneedle\n\n";
        let doc = Document::from_source("doc", source).unwrap();
        let cancel = AtomicBool::new(false);
        let mut seen = 0;
        let completed = doc.search_cancellable("needle", false, &cancel, |_| {
            seen += 1;
            false
        });
        assert!(!completed);
        assert_eq!(seen, 1);
        assert_eq!(doc.search("needle", false).len(), 3);
    }

    #[test]
    fn section_and_anchor_map_to_top_level_blocks() {
        let source = "# A\n\npara\n\n## B\n\nbody\n\n### C\n\nmore\n";
        let doc = Document::from_source("doc", source).unwrap();
        assert_eq!(doc.section_for_block(0).unwrap().anchor, "a");
        assert_eq!(doc.section_for_block(1).unwrap().anchor, "a");
        assert_eq!(doc.section_for_block(3).unwrap().anchor, "b");
        assert_eq!(doc.section_for_block(5).unwrap().anchor, "c");
        assert_eq!(doc.block_for_anchor("b"), Some(2));
        assert_eq!(doc.block_for_anchor("c"), Some(4));
        assert_eq!(doc.block_for_anchor("missing"), None);
    }

    #[test]
    fn block_span_stays_compact_for_large_documents() {
        assert!(std::mem::size_of::<BlockSpan>() <= 12);
    }

    #[test]
    fn chunked_index_matches_single_for_large_source() {
        let mut source = String::new();
        while source.len() < SINGLE_PARSE_LIMIT + 1024 {
            source.push_str(
                "## 重复标题\n\n正文 **加粗**，带 [引用][ref]。\n\n```rust\nfn section() {}\n```\n\n\
                 [ref]: https://example.com\n\n- 列表一\n- 列表二\n\n## 重复标题\n\n结尾。\n\n",
            );
        }
        let single = build_index_single(&source, true);
        let chunked = build_index_chunked(&source);
        assert_eq!(chunked.spans.len(), single.spans.len());
        for (left, right) in chunked.spans.iter().zip(single.spans.iter()) {
            assert_eq!(
                (left.start, left.end, left.kind),
                (right.start, right.end, right.kind)
            );
        }
        assert_eq!(chunked.outline.snapshot(), single.outline.snapshot());
    }
}
