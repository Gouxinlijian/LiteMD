//! 结构化渲染文档的纯文本提取，供标题、搜索与书签标题使用。

use crate::model::{Block, Inline};

pub fn inline_plain_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    collect_inline(inlines, &mut out);
    out
}

pub fn block_plain_text(block: &Block) -> String {
    match block {
        Block::Heading { inlines, .. } | Block::Paragraph { inlines } => inline_plain_text(inlines),
        Block::CodeBlock { code, .. } => code.clone(),
        Block::List { items, .. } => items
            .iter()
            .map(|item| {
                item.blocks
                    .iter()
                    .map(block_plain_text)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Block::BlockQuote { blocks } => blocks
            .iter()
            .map(block_plain_text)
            .collect::<Vec<_>>()
            .join("\n"),
        Block::Table { header, rows, .. } => {
            let mut lines = Vec::with_capacity(rows.len() + 1);
            lines.push(
                header
                    .iter()
                    .map(|cell| inline_plain_text(cell))
                    .collect::<Vec<_>>()
                    .join("\t"),
            );
            for row in rows {
                lines.push(
                    row.iter()
                        .map(|cell| inline_plain_text(cell))
                        .collect::<Vec<_>>()
                        .join("\t"),
                );
            }
            lines.join("\n")
        }
        Block::Html { html } => html.clone(),
        Block::Rule => String::new(),
    }
}

fn collect_inline(inlines: &[Inline], out: &mut String) {
    for inline in inlines {
        match inline {
            Inline::Text { text } | Inline::Code { text } => out.push_str(text),
            Inline::Emphasis { children }
            | Inline::Strong { children }
            | Inline::Strikethrough { children }
            | Inline::Link { children, .. } => collect_inline(children, out),
            Inline::Image { alt, .. } => out.push_str(alt),
            Inline::SoftBreak | Inline::HardBreak => out.push(' '),
            Inline::Html { .. } => {}
        }
    }
}
