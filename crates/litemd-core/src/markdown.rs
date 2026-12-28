use std::collections::HashMap;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

use crate::model::{Alignment, Block, Inline, ListItem, OutlineItem, RenderDocument};
use crate::text::inline_plain_text;

/// 解析 Markdown 源为结构化渲染文档。
///
/// 支持 CommonMark 基础块/行内、删除线、任务列表、表格与原始 HTML 透传；
/// 脚注与数学公式以纯文本保留。
pub fn parse_markdown(document_id: impl Into<String>, source: &str) -> RenderDocument {
    let options =
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES;
    let parser = Parser::new_ext(source, options);
    let mut builder = Builder::new();
    for event in parser {
        builder.handle(event);
    }
    builder.finish(document_id.into())
}

enum Container {
    Document(Vec<Block>),
    BlockQuote(Vec<Block>),
    List {
        ordered: bool,
        start: Option<u64>,
        items: Vec<ListItem>,
    },
    Item {
        blocks: Vec<Block>,
    },
}

enum Active {
    Paragraph {
        inlines: Vec<Inline>,
        task_marker: Option<bool>,
    },
    Heading {
        level: u8,
        inlines: Vec<Inline>,
    },
    CodeBlock {
        language: Option<String>,
        code: String,
    },
    HtmlBlock {
        html: String,
    },
    TableCell {
        inlines: Vec<Inline>,
    },
}

enum InlineFrame {
    Emphasis(Vec<Inline>),
    Strong(Vec<Inline>),
    Strikethrough(Vec<Inline>),
    Link {
        url: String,
        title: Option<String>,
        children: Vec<Inline>,
    },
    Image {
        url: String,
        title: Option<String>,
        alt: String,
    },
}

struct Builder {
    containers: Vec<Container>,
    active: Option<Active>,
    inline_stack: Vec<InlineFrame>,
    outline: Vec<OutlineItem>,
    slug_counts: HashMap<String, usize>,
    pending_task_marker: Option<bool>,
    table: Option<TableBuilder>,
}

struct TableBuilder {
    alignments: Vec<Alignment>,
    header: Vec<Vec<Inline>>,
    rows: Vec<Vec<Vec<Inline>>>,
    current_row: Vec<Vec<Inline>>,
    in_header: bool,
}

impl Builder {
    fn new() -> Self {
        Self {
            containers: vec![Container::Document(Vec::new())],
            active: None,
            inline_stack: Vec::new(),
            outline: Vec::new(),
            slug_counts: HashMap::new(),
            pending_task_marker: None,
            table: None,
        }
    }

    fn handle(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => {
                self.ensure_inline_context();
                match self.active.as_mut() {
                    Some(Active::Paragraph { .. })
                    | Some(Active::Heading { .. })
                    | Some(Active::TableCell { .. }) => {
                        self.push_inline(Inline::Text {
                            text: text.into_string(),
                        });
                    }
                    Some(Active::CodeBlock { code, .. }) => code.push_str(&text),
                    Some(Active::HtmlBlock { html }) => html.push_str(&text),
                    None => {}
                }
            }
            Event::Code(text) => {
                self.ensure_inline_context();
                self.push_inline(Inline::Code {
                    text: text.into_string(),
                });
            }
            Event::Html(html) => {
                self.ensure_inline_context();
                match self.active.as_mut() {
                    Some(Active::HtmlBlock { html: buffer }) => buffer.push_str(&html),
                    _ => self.push_inline(Inline::Html {
                        html: html.into_string(),
                    }),
                }
            }
            Event::InlineHtml(html) => {
                self.ensure_inline_context();
                self.push_inline(Inline::Html {
                    html: html.into_string(),
                });
            }
            Event::SoftBreak => {
                self.ensure_inline_context();
                self.push_inline(Inline::SoftBreak);
            }
            Event::HardBreak => {
                self.ensure_inline_context();
                self.push_inline(Inline::HardBreak);
            }
            Event::Rule => self.push_block(Block::Rule),
            Event::TaskListMarker(checked) => {
                if let Some(Active::Paragraph { task_marker, .. }) = self.active.as_mut() {
                    *task_marker = Some(checked);
                } else {
                    self.pending_task_marker = Some(checked);
                }
            }
            Event::InlineMath(text) => {
                self.ensure_inline_context();
                self.push_inline(Inline::Text {
                    text: format!("${text}$"),
                });
            }
            Event::DisplayMath(text) => {
                self.ensure_inline_context();
                self.push_inline(Inline::Text {
                    text: format!("$${text}$$"),
                });
            }
            Event::FootnoteReference(label) => {
                self.ensure_inline_context();
                self.push_inline(Inline::Text {
                    text: format!("[^{label}]"),
                });
            }
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => {
                self.active = Some(Active::Paragraph {
                    inlines: Vec::new(),
                    task_marker: None,
                });
            }
            Tag::Heading { level, .. } => {
                self.active = Some(Active::Heading {
                    level: level as u8,
                    inlines: Vec::new(),
                });
            }
            Tag::BlockQuote(_) => self.containers.push(Container::BlockQuote(Vec::new())),
            Tag::CodeBlock(kind) => {
                let language = match kind {
                    CodeBlockKind::Fenced(lang) if !lang.is_empty() => Some(lang.into_string()),
                    _ => None,
                };
                self.active = Some(Active::CodeBlock {
                    language,
                    code: String::new(),
                });
            }
            Tag::HtmlBlock => {
                self.active = Some(Active::HtmlBlock {
                    html: String::new(),
                });
            }
            Tag::List(start) => self.containers.push(Container::List {
                ordered: start.is_some(),
                start,
                items: Vec::new(),
            }),
            Tag::Item => self.containers.push(Container::Item { blocks: Vec::new() }),
            Tag::Table(alignments) => {
                self.table = Some(TableBuilder {
                    alignments: alignments
                        .into_iter()
                        .map(|alignment| match alignment {
                            pulldown_cmark::Alignment::None => Alignment::None,
                            pulldown_cmark::Alignment::Left => Alignment::Left,
                            pulldown_cmark::Alignment::Center => Alignment::Center,
                            pulldown_cmark::Alignment::Right => Alignment::Right,
                        })
                        .collect(),
                    header: Vec::new(),
                    rows: Vec::new(),
                    current_row: Vec::new(),
                    in_header: false,
                });
            }
            Tag::TableHead => {
                if let Some(table) = self.table.as_mut() {
                    table.in_header = true;
                }
            }
            Tag::TableRow => {
                if let Some(table) = self.table.as_mut() {
                    table.current_row.clear();
                }
            }
            Tag::TableCell => {
                self.active = Some(Active::TableCell {
                    inlines: Vec::new(),
                });
            }
            Tag::Emphasis => {
                self.ensure_inline_context();
                self.inline_stack.push(InlineFrame::Emphasis(Vec::new()));
            }
            Tag::Strong => {
                self.ensure_inline_context();
                self.inline_stack.push(InlineFrame::Strong(Vec::new()));
            }
            Tag::Strikethrough => {
                self.ensure_inline_context();
                self.inline_stack
                    .push(InlineFrame::Strikethrough(Vec::new()))
            }
            Tag::Link {
                dest_url, title, ..
            } => {
                self.ensure_inline_context();
                self.inline_stack.push(InlineFrame::Link {
                    url: dest_url.into_string(),
                    title: non_empty(title.as_ref()),
                    children: Vec::new(),
                });
            }
            Tag::Image {
                dest_url, title, ..
            } => {
                self.ensure_inline_context();
                self.inline_stack.push(InlineFrame::Image {
                    url: dest_url.into_string(),
                    title: non_empty(title.as_ref()),
                    alt: String::new(),
                });
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                if let Some(Active::Paragraph {
                    inlines,
                    task_marker,
                }) = self.active.take()
                {
                    if task_marker.is_some() {
                        self.pending_task_marker = task_marker;
                    }
                    self.push_block(Block::Paragraph { inlines });
                }
            }
            TagEnd::Heading(_) => {
                if let Some(Active::Heading { level, inlines }) = self.active.take() {
                    let title = plain_text(&inlines);
                    let anchor = self.unique_slug(&title);
                    self.outline.push(OutlineItem {
                        level,
                        anchor: anchor.clone(),
                        title,
                    });
                    self.push_block(Block::Heading {
                        level,
                        anchor,
                        inlines,
                    });
                }
            }
            TagEnd::CodeBlock => {
                if let Some(Active::CodeBlock { language, code }) = self.active.take() {
                    self.push_block(Block::CodeBlock { language, code });
                }
            }
            TagEnd::HtmlBlock => {
                if let Some(Active::HtmlBlock { html }) = self.active.take() {
                    self.push_block(Block::Html { html });
                }
            }
            TagEnd::BlockQuote(_) => {
                if let Some(Container::BlockQuote(blocks)) = self.containers.pop() {
                    self.push_block(Block::BlockQuote { blocks });
                }
            }
            TagEnd::Item => {
                if let Some(Active::Paragraph {
                    inlines,
                    task_marker,
                }) = self.active.take()
                {
                    if task_marker.is_some() {
                        self.pending_task_marker = task_marker;
                    }
                    self.push_block(Block::Paragraph { inlines });
                }
                if let Some(Container::Item { blocks }) = self.containers.pop() {
                    let checked = self.pending_task_marker.take();
                    if let Some(Container::List { items, .. }) = self.containers.last_mut() {
                        items.push(ListItem { checked, blocks });
                    }
                }
            }
            TagEnd::List(_) => {
                if let Some(Container::List {
                    ordered,
                    start,
                    items,
                }) = self.containers.pop()
                {
                    self.push_block(Block::List {
                        ordered,
                        start,
                        items,
                    });
                }
            }
            TagEnd::TableCell => {
                if let Some(Active::TableCell { inlines }) = self.active.take() {
                    if let Some(table) = self.table.as_mut() {
                        table.current_row.push(inlines);
                    }
                }
            }
            TagEnd::TableHead => {
                if let Some(table) = self.table.as_mut() {
                    if table.in_header {
                        table.header = std::mem::take(&mut table.current_row);
                        table.in_header = false;
                    }
                }
            }
            TagEnd::TableRow => {
                if let Some(table) = self.table.as_mut() {
                    let row = std::mem::take(&mut table.current_row);
                    table.rows.push(row);
                }
            }
            TagEnd::Table => {
                if let Some(table) = self.table.take() {
                    self.push_block(Block::Table {
                        alignments: table.alignments,
                        header: table.header,
                        rows: table.rows,
                    });
                }
            }
            TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Link
            | TagEnd::Image => self.close_inline(),
            _ => {}
        }
    }

    fn close_inline(&mut self) {
        let Some(frame) = self.inline_stack.pop() else {
            return;
        };
        let inline = match frame {
            InlineFrame::Emphasis(children) => Inline::Emphasis { children },
            InlineFrame::Strong(children) => Inline::Strong { children },
            InlineFrame::Strikethrough(children) => Inline::Strikethrough { children },
            InlineFrame::Link {
                url,
                title,
                children,
            } => Inline::Link {
                url,
                title,
                children,
            },
            InlineFrame::Image { url, title, alt } => Inline::Image { url, title, alt },
        };
        self.push_inline(inline);
    }

    /// 紧凑列表项不产生 Paragraph 标签，这里为其补一个隐式段落。
    fn ensure_inline_context(&mut self) {
        if self.active.is_none() && matches!(self.containers.last(), Some(Container::Item { .. })) {
            self.active = Some(Active::Paragraph {
                inlines: Vec::new(),
                task_marker: None,
            });
        }
    }

    fn push_inline(&mut self, inline: Inline) {
        // 图片 alt 文本只收集纯文本内容（含嵌套强调等行内标记）。
        if let Some(InlineFrame::Image { alt, .. }) = self
            .inline_stack
            .iter_mut()
            .rev()
            .find(|frame| matches!(frame, InlineFrame::Image { .. }))
        {
            alt.push_str(&inline_plain_text(std::slice::from_ref(&inline)));
            return;
        }
        if let Some(frame) = self.inline_stack.last_mut() {
            match frame {
                InlineFrame::Emphasis(children)
                | InlineFrame::Strong(children)
                | InlineFrame::Strikethrough(children)
                | InlineFrame::Link { children, .. } => merge_text(children, inline),
                InlineFrame::Image { alt, .. } => {
                    alt.push_str(&inline_plain_text(std::slice::from_ref(&inline)));
                }
            }
            return;
        }
        if let Some(Active::Paragraph { inlines, .. })
        | Some(Active::Heading { inlines, .. })
        | Some(Active::TableCell { inlines }) = self.active.as_mut()
        {
            merge_text(inlines, inline);
        }
    }

    fn push_block(&mut self, block: Block) {
        match self.containers.last_mut() {
            Some(Container::Document(blocks))
            | Some(Container::BlockQuote(blocks))
            | Some(Container::Item { blocks }) => blocks.push(block),
            _ => {}
        }
    }

    fn unique_slug(&mut self, title: &str) -> String {
        let base = slugify(title);
        let count = self.slug_counts.entry(base.clone()).or_insert(0);
        let slug = if *count == 0 {
            base.clone()
        } else {
            format!("{base}-{count}")
        };
        *count += 1;
        slug
    }

    fn finish(self, document_id: String) -> RenderDocument {
        let mut blocks = match self.containers.into_iter().next() {
            Some(Container::Document(blocks)) => blocks,
            _ => Vec::new(),
        };
        let outline = self.outline;
        // 独立的 `[TOC]` 段落展开为指向本页标题锚点的目录列表。
        for block in &mut blocks {
            let is_toc = matches!(
                block,
                Block::Paragraph { inlines } if inline_plain_text(inlines).trim().eq_ignore_ascii_case("[toc]")
            );
            if is_toc {
                let items = outline
                    .iter()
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
                    .collect();
                *block = Block::List {
                    ordered: false,
                    start: None,
                    items,
                };
            }
        }
        RenderDocument {
            id: document_id,
            blocks,
            outline,
        }
    }
}

fn merge_text(inlines: &mut Vec<Inline>, inline: Inline) {
    if let Inline::Text { text } = &inline {
        if let Some(Inline::Text { text: last }) = inlines.last_mut() {
            last.push_str(text);
            return;
        }
    }
    inlines.push(inline);
}

fn non_empty(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// 简化 slug：保留字母数字（含中文）、下划线、连字符，空白折叠为连字符。
pub fn slugify(text: &str) -> String {
    let mut slug = String::new();
    let mut last_was_dash = true;
    for ch in text.trim().chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() || ch == '_' {
            slug.push(ch);
            last_was_dash = false;
        } else if ch == '-' {
            if !last_was_dash {
                slug.push('-');
                last_was_dash = true;
            }
        } else if ch.is_whitespace() && !last_was_dash {
            slug.push('-');
            last_was_dash = true;
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        "section".to_string()
    } else {
        slug.to_string()
    }
}

fn plain_text(inlines: &[Inline]) -> String {
    inline_plain_text(inlines)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"# 标题一

Hello **world** and *italic* ~~gone~~ `code` [link](https://example.com "t") ![alt *x*](img.png)

> 引用里的话

```rust
fn main() {}
```

- [x] 已完成
- [ ] 待办

1. 第一
2. 第二

---

## 标题一

### C++ & Rust
"#;

    #[test]
    fn parses_blocks_and_inlines() {
        let doc = parse_markdown("doc-1", SAMPLE);
        assert_eq!(doc.id, "doc-1");
        assert_eq!(doc.blocks.len(), 9);

        let Block::Heading {
            level,
            anchor,
            inlines,
        } = &doc.blocks[0]
        else {
            panic!("first block should be heading");
        };
        assert_eq!(*level, 1);
        assert_eq!(anchor, "标题一");
        assert_eq!(plain_text(inlines), "标题一");

        let Block::Paragraph { inlines } = &doc.blocks[1] else {
            panic!("second block should be paragraph");
        };
        assert!(matches!(&inlines[1], Inline::Strong { .. }));
        assert!(matches!(&inlines[3], Inline::Emphasis { .. }));
        assert!(matches!(&inlines[5], Inline::Strikethrough { .. }));
        assert!(matches!(&inlines[7], Inline::Code { text } if text == "code"));
        let Inline::Link { url, title, .. } = &inlines[9] else {
            panic!("link expected");
        };
        assert_eq!(url, "https://example.com");
        assert_eq!(title.as_deref(), Some("t"));
        let Inline::Image { url, alt, .. } = &inlines[11] else {
            panic!("image expected");
        };
        assert_eq!(url, "img.png");
        assert_eq!(alt, "alt x");

        let Block::BlockQuote { blocks } = &doc.blocks[2] else {
            panic!("blockquote expected");
        };
        assert_eq!(blocks.len(), 1);

        let Block::CodeBlock { language, code } = &doc.blocks[3] else {
            panic!("code block expected");
        };
        assert_eq!(language.as_deref(), Some("rust"));
        assert_eq!(code, "fn main() {}\n");

        let Block::List {
            ordered: false,
            items,
            ..
        } = &doc.blocks[4]
        else {
            panic!("unordered list expected");
        };
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].checked, Some(true));
        assert_eq!(items[1].checked, Some(false));
        let Block::Paragraph { inlines } = &items[0].blocks[0] else {
            panic!("list item should contain paragraph");
        };
        assert_eq!(plain_text(inlines), "已完成");

        let Block::List {
            ordered: true,
            start: Some(1),
            items,
        } = &doc.blocks[5]
        else {
            panic!("ordered list expected");
        };
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].checked, None);

        assert!(matches!(doc.blocks[6], Block::Rule));
    }

    #[test]
    fn outline_deduplicates_anchors() {
        let doc = parse_markdown("doc", SAMPLE);
        let anchors: Vec<&str> = doc.outline.iter().map(|h| h.anchor.as_str()).collect();
        assert_eq!(anchors, vec!["标题一", "标题一-1", "c-rust"]);
        assert_eq!(doc.outline[0].level, 1);
        assert_eq!(doc.outline[1].level, 2);
        assert_eq!(doc.outline[2].level, 3);
        assert_eq!(doc.outline[2].title, "C++ & Rust");
    }

    #[test]
    fn blocks_in_range_and_json_roundtrip() {
        let doc = parse_markdown("doc", SAMPLE);
        assert_eq!(doc.blocks_in_range(1, 2).len(), 2);
        assert!(doc.blocks_in_range(100, 5).is_empty());

        let json = serde_json::to_string(&doc).unwrap();
        let back: RenderDocument = serde_json::from_str(&json).unwrap();
        assert_eq!(doc, back);
    }

    #[test]
    fn empty_document_and_empty_heading_anchor() {
        let doc = parse_markdown("empty", "");
        assert!(doc.blocks.is_empty());
        assert!(doc.outline.is_empty());

        let doc = parse_markdown("h", "# \n");
        assert_eq!(doc.outline.len(), 1);
        assert_eq!(doc.outline[0].anchor, "section");
    }

    #[test]
    fn parses_tables_with_alignment_and_inline_formatting() {
        let doc = parse_markdown(
            "table",
            "| Left | Center | Right |\n| :--- | :---: | ---: |\n| **a** | `b` | [c](https://example.com) |\n",
        );
        assert_eq!(doc.blocks.len(), 1);
        assert!(doc.outline.is_empty());
        let Block::Table {
            alignments,
            header,
            rows,
        } = &doc.blocks[0]
        else {
            panic!("table expected");
        };
        assert_eq!(
            alignments,
            &vec![Alignment::Left, Alignment::Center, Alignment::Right]
        );
        assert_eq!(header.len(), 3);
        assert_eq!(inline_plain_text(&header[0]), "Left");
        assert_eq!(inline_plain_text(&header[1]), "Center");
        assert_eq!(inline_plain_text(&header[2]), "Right");
        assert_eq!(rows.len(), 1);
        assert!(matches!(rows[0][0][0], Inline::Strong { .. }));
        assert!(matches!(rows[0][1][0], Inline::Code { .. }));
        assert!(matches!(rows[0][2][0], Inline::Link { .. }));
        assert_eq!(inline_plain_text(&rows[0][2]), "c");
    }

    #[test]
    fn expands_toc_placeholder_to_anchor_links() {
        let doc = parse_markdown("toc", "# 开始\n\n[TOC]\n\n## 指南\n\n### 深入\n\n## 指南\n");
        assert_eq!(doc.outline.len(), 4);
        assert_eq!(doc.blocks.len(), 5);
        let Block::List {
            ordered: false,
            items,
            ..
        } = &doc.blocks[1]
        else {
            panic!("toc list expected");
        };
        assert_eq!(items.len(), 4);
        let expected = [
            ("#开始", "开始"),
            ("#指南", "指南"),
            ("#深入", "深入"),
            ("#指南-1", "指南"),
        ];
        for (item, (url, title)) in items.iter().zip(expected) {
            let Block::Paragraph { inlines } = &item.blocks[0] else {
                panic!("toc item paragraph expected");
            };
            let Inline::Link {
                url: actual,
                children,
                ..
            } = &inlines[0]
            else {
                panic!("toc item link expected");
            };
            assert_eq!(actual, url);
            assert_eq!(inline_plain_text(children), title);
        }
    }
}
