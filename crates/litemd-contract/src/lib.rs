//! LiteMD 二进制数据契约（版本化，无 JSON、无整文档拷贝）。
//!
//! 编码采用小端固定宽度整数与长度前缀 UTF-8 字符串：
//! - 魔数 `LMD2` + 协议版本 `u16` + 消息类型 `u8`
//! - 字符串：`u32` 字节长度 + UTF-8 内容
//! - 可选值：`u8` 标志 + 值
//! - 块/行内/大纲列表：`u32` 数量 + 逐项

use litemd_core::model::{Alignment, Block, Inline, ListItem, OutlineItem};

/// 二进制协议魔数。
pub const MAGIC: [u8; 4] = *b"LMD2";
/// 当前协议版本。
pub const VERSION: u16 = 1;
/// 块列表消息类型。
pub const MESSAGE_BLOCKS: u8 = 1;
/// 大纲消息类型。
pub const MESSAGE_OUTLINE: u8 = 2;

/// 协议错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContractError {
    /// 数据不完整。
    UnexpectedEof,
    /// 魔数不匹配。
    InvalidMagic,
    /// 协议版本或消息类型不受支持。
    Unsupported { version: u16, message: u8 },
    /// 标签未知。
    InvalidTag(u8),
    /// 标志位非法。
    InvalidFlag(u8),
    /// 字符串不是合法 UTF-8。
    InvalidUtf8,
    /// 长度超出实现限制。
    TooLarge,
}

impl std::fmt::Display for ContractError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of binary data"),
            Self::InvalidMagic => write!(f, "invalid binary magic"),
            Self::Unsupported { version, message } => {
                write!(f, "unsupported binary version {version} message {message}")
            }
            Self::InvalidTag(tag) => write!(f, "invalid tag {tag}"),
            Self::InvalidFlag(flag) => write!(f, "invalid flag {flag}"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 in binary string"),
            Self::TooLarge => write!(f, "binary message too large"),
        }
    }
}

impl std::error::Error for ContractError {}

fn write_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn write_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn write_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn write_string(out: &mut Vec<u8>, value: &str) -> Result<(), ContractError> {
    let len = u32::try_from(value.len()).map_err(|_| ContractError::TooLarge)?;
    write_u32(out, len);
    out.extend_from_slice(value.as_bytes());
    Ok(())
}

fn write_optional_string(out: &mut Vec<u8>, value: Option<&String>) -> Result<(), ContractError> {
    match value {
        Some(value) => {
            out.push(1);
            write_string(out, value)
        }
        None => {
            out.push(0);
            Ok(())
        }
    }
}

fn write_inlines(out: &mut Vec<u8>, inlines: &[Inline]) -> Result<(), ContractError> {
    write_u32(
        out,
        u32::try_from(inlines.len()).map_err(|_| ContractError::TooLarge)?,
    );
    for inline in inlines {
        match inline {
            Inline::Text { text } => {
                out.push(1);
                write_string(out, text)?;
            }
            Inline::Code { text } => {
                out.push(2);
                write_string(out, text)?;
            }
            Inline::Emphasis { children } => {
                out.push(3);
                write_inlines(out, children)?;
            }
            Inline::Strong { children } => {
                out.push(4);
                write_inlines(out, children)?;
            }
            Inline::Strikethrough { children } => {
                out.push(5);
                write_inlines(out, children)?;
            }
            Inline::Link {
                url,
                title,
                children,
            } => {
                out.push(6);
                write_string(out, url)?;
                write_optional_string(out, title.as_ref())?;
                write_inlines(out, children)?;
            }
            Inline::Image { url, title, alt } => {
                out.push(7);
                write_string(out, url)?;
                write_optional_string(out, title.as_ref())?;
                write_string(out, alt)?;
            }
            Inline::SoftBreak => out.push(8),
            Inline::HardBreak => out.push(9),
            Inline::Html { html } => {
                out.push(10);
                write_string(out, html)?;
            }
        }
    }
    Ok(())
}

fn write_blocks(out: &mut Vec<u8>, blocks: &[Block]) -> Result<(), ContractError> {
    write_u32(
        out,
        u32::try_from(blocks.len()).map_err(|_| ContractError::TooLarge)?,
    );
    for block in blocks {
        write_block(out, block)?;
    }
    Ok(())
}

fn write_block(out: &mut Vec<u8>, block: &Block) -> Result<(), ContractError> {
    match block {
        Block::Heading {
            level,
            anchor,
            inlines,
        } => {
            out.push(1);
            out.push(*level);
            write_string(out, anchor)?;
            write_inlines(out, inlines)?;
        }
        Block::Paragraph { inlines } => {
            out.push(2);
            write_inlines(out, inlines)?;
        }
        Block::CodeBlock { language, code } => {
            out.push(3);
            write_optional_string(out, language.as_ref())?;
            write_string(out, code)?;
        }
        Block::List {
            ordered,
            start,
            items,
        } => {
            out.push(4);
            out.push(u8::from(*ordered));
            match start {
                Some(start) => {
                    out.push(1);
                    write_u64(out, *start);
                }
                None => out.push(0),
            }
            write_list_items(out, items)?;
        }
        Block::BlockQuote { blocks } => {
            out.push(5);
            write_blocks(out, blocks)?;
        }
        Block::Table {
            alignments,
            header,
            rows,
        } => {
            out.push(6);
            write_u32(
                out,
                u32::try_from(alignments.len()).map_err(|_| ContractError::TooLarge)?,
            );
            for alignment in alignments {
                out.push(match alignment {
                    Alignment::None => 0,
                    Alignment::Left => 1,
                    Alignment::Center => 2,
                    Alignment::Right => 3,
                });
            }
            write_table_row(out, header)?;
            write_u32(
                out,
                u32::try_from(rows.len()).map_err(|_| ContractError::TooLarge)?,
            );
            for row in rows {
                write_table_row(out, row)?;
            }
        }
        Block::Html { html } => {
            out.push(7);
            write_string(out, html)?;
        }
        Block::Rule => out.push(8),
    }
    Ok(())
}

fn write_list_items(out: &mut Vec<u8>, items: &[ListItem]) -> Result<(), ContractError> {
    write_u32(
        out,
        u32::try_from(items.len()).map_err(|_| ContractError::TooLarge)?,
    );
    for item in items {
        match item.checked {
            Some(checked) => {
                out.push(1);
                out.push(u8::from(checked));
            }
            None => out.push(0),
        }
        write_blocks(out, &item.blocks)?;
    }
    Ok(())
}

fn write_table_row(out: &mut Vec<u8>, row: &[Vec<Inline>]) -> Result<(), ContractError> {
    write_u32(
        out,
        u32::try_from(row.len()).map_err(|_| ContractError::TooLarge)?,
    );
    for cell in row {
        write_inlines(out, cell)?;
    }
    Ok(())
}

fn begin_message(out: &mut Vec<u8>, message: u8) {
    out.extend_from_slice(&MAGIC);
    write_u16(out, VERSION);
    out.push(message);
}

/// 把块列表编码成版本化二进制消息。
pub fn encode_blocks(blocks: &[Block]) -> Result<Vec<u8>, ContractError> {
    let mut out = Vec::new();
    begin_message(&mut out, MESSAGE_BLOCKS);
    write_blocks(&mut out, blocks)?;
    Ok(out)
}

/// 把大纲编码成版本化二进制消息。
pub fn encode_outline(outline: &[OutlineItem]) -> Result<Vec<u8>, ContractError> {
    let mut out = Vec::new();
    begin_message(&mut out, MESSAGE_OUTLINE);
    write_u32(
        &mut out,
        u32::try_from(outline.len()).map_err(|_| ContractError::TooLarge)?,
    );
    for item in outline {
        out.push(item.level);
        write_string(&mut out, &item.anchor)?;
        write_string(&mut out, &item.title)?;
    }
    Ok(out)
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], ContractError> {
        let end = self.pos.checked_add(len).ok_or(ContractError::TooLarge)?;
        if end > self.data.len() {
            return Err(ContractError::UnexpectedEof);
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, ContractError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, ContractError> {
        Ok(u16::from_le_bytes(
            self.take(2)?.try_into().expect("2 bytes"),
        ))
    }

    fn u32(&mut self) -> Result<u32, ContractError> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }

    fn u64(&mut self) -> Result<u64, ContractError> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }

    fn string(&mut self) -> Result<String, ContractError> {
        let len = self.u32()? as usize;
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| ContractError::InvalidUtf8)
    }

    fn optional_string(&mut self) -> Result<Option<String>, ContractError> {
        match self.u8()? {
            0 => Ok(None),
            1 => self.string().map(Some),
            flag => Err(ContractError::InvalidFlag(flag)),
        }
    }

    fn bool(&mut self) -> Result<bool, ContractError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            flag => Err(ContractError::InvalidFlag(flag)),
        }
    }

    fn header(&mut self, expected_message: u8) -> Result<(), ContractError> {
        if self.take(4)? != MAGIC {
            return Err(ContractError::InvalidMagic);
        }
        let version = self.u16()?;
        let message = self.u8()?;
        if version != VERSION || message != expected_message {
            return Err(ContractError::Unsupported { version, message });
        }
        Ok(())
    }

    fn inlines(&mut self) -> Result<Vec<Inline>, ContractError> {
        let len = self.u32()? as usize;
        let mut inlines = Vec::with_capacity(len.min(1024));
        for _ in 0..len {
            inlines.push(match self.u8()? {
                1 => Inline::Text {
                    text: self.string()?,
                },
                2 => Inline::Code {
                    text: self.string()?,
                },
                3 => Inline::Emphasis {
                    children: self.inlines()?,
                },
                4 => Inline::Strong {
                    children: self.inlines()?,
                },
                5 => Inline::Strikethrough {
                    children: self.inlines()?,
                },
                6 => Inline::Link {
                    url: self.string()?,
                    title: self.optional_string()?,
                    children: self.inlines()?,
                },
                7 => Inline::Image {
                    url: self.string()?,
                    title: self.optional_string()?,
                    alt: self.string()?,
                },
                8 => Inline::SoftBreak,
                9 => Inline::HardBreak,
                10 => Inline::Html {
                    html: self.string()?,
                },
                tag => return Err(ContractError::InvalidTag(tag)),
            });
        }
        Ok(inlines)
    }

    fn blocks(&mut self) -> Result<Vec<Block>, ContractError> {
        let len = self.u32()? as usize;
        let mut blocks = Vec::with_capacity(len.min(256));
        for _ in 0..len {
            blocks.push(self.block()?);
        }
        Ok(blocks)
    }

    fn block(&mut self) -> Result<Block, ContractError> {
        Ok(match self.u8()? {
            1 => Block::Heading {
                level: self.u8()?,
                anchor: self.string()?,
                inlines: self.inlines()?,
            },
            2 => Block::Paragraph {
                inlines: self.inlines()?,
            },
            3 => Block::CodeBlock {
                language: self.optional_string()?,
                code: self.string()?,
            },
            4 => {
                let ordered = self.bool()?;
                let start = match self.u8()? {
                    0 => None,
                    1 => Some(self.u64()?),
                    flag => return Err(ContractError::InvalidFlag(flag)),
                };
                Block::List {
                    ordered,
                    start,
                    items: self.list_items()?,
                }
            }
            5 => Block::BlockQuote {
                blocks: self.blocks()?,
            },
            6 => {
                let align_len = self.u32()? as usize;
                let mut alignments = Vec::with_capacity(align_len.min(16));
                for _ in 0..align_len {
                    alignments.push(match self.u8()? {
                        0 => Alignment::None,
                        1 => Alignment::Left,
                        2 => Alignment::Center,
                        3 => Alignment::Right,
                        tag => return Err(ContractError::InvalidTag(tag)),
                    });
                }
                let header = self.table_row()?;
                let row_len = self.u32()? as usize;
                let mut rows = Vec::with_capacity(row_len.min(64));
                for _ in 0..row_len {
                    rows.push(self.table_row()?);
                }
                Block::Table {
                    alignments,
                    header,
                    rows,
                }
            }
            7 => Block::Html {
                html: self.string()?,
            },
            8 => Block::Rule,
            tag => return Err(ContractError::InvalidTag(tag)),
        })
    }

    fn list_items(&mut self) -> Result<Vec<ListItem>, ContractError> {
        let len = self.u32()? as usize;
        let mut items = Vec::with_capacity(len.min(256));
        for _ in 0..len {
            let checked = match self.u8()? {
                0 => None,
                1 => Some(self.bool()?),
                flag => return Err(ContractError::InvalidFlag(flag)),
            };
            items.push(ListItem {
                checked,
                blocks: self.blocks()?,
            });
        }
        Ok(items)
    }

    fn table_row(&mut self) -> Result<Vec<Vec<Inline>>, ContractError> {
        let len = self.u32()? as usize;
        let mut row = Vec::with_capacity(len.min(16));
        for _ in 0..len {
            row.push(self.inlines()?);
        }
        Ok(row)
    }
}

/// 解码块列表二进制消息。
pub fn decode_blocks(data: &[u8]) -> Result<Vec<Block>, ContractError> {
    let mut reader = Reader::new(data);
    reader.header(MESSAGE_BLOCKS)?;
    let blocks = reader.blocks()?;
    if reader.pos != data.len() {
        return Err(ContractError::TooLarge);
    }
    Ok(blocks)
}

/// 解码大纲二进制消息。
pub fn decode_outline(data: &[u8]) -> Result<Vec<OutlineItem>, ContractError> {
    let mut reader = Reader::new(data);
    reader.header(MESSAGE_OUTLINE)?;
    let len = reader.u32()? as usize;
    let mut outline = Vec::with_capacity(len.min(1024));
    for _ in 0..len {
        outline.push(OutlineItem {
            level: reader.u8()?,
            anchor: reader.string()?,
            title: reader.string()?,
        });
    }
    if reader.pos != data.len() {
        return Err(ContractError::TooLarge);
    }
    Ok(outline)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_blocks() -> Vec<Block> {
        vec![
            Block::Heading {
                level: 2,
                anchor: "标题".into(),
                inlines: vec![
                    Inline::Text {
                        text: "标题".into(),
                    },
                    Inline::Code {
                        text: "code".into(),
                    },
                    Inline::Link {
                        url: "https://example.com".into(),
                        title: Some("t".into()),
                        children: vec![Inline::Strong {
                            children: vec![Inline::Text {
                                text: "链接".into(),
                            }],
                        }],
                    },
                    Inline::Image {
                        url: "a.png".into(),
                        title: None,
                        alt: "图".into(),
                    },
                    Inline::SoftBreak,
                    Inline::HardBreak,
                    Inline::Html {
                        html: "<span>".into(),
                    },
                ],
            },
            Block::Paragraph {
                inlines: vec![Inline::Emphasis {
                    children: vec![Inline::Text {
                        text: "强调".into(),
                    }],
                }],
            },
            Block::CodeBlock {
                language: Some("rust".into()),
                code: "fn main() {}\n".into(),
            },
            Block::List {
                ordered: true,
                start: Some(3),
                items: vec![
                    ListItem {
                        checked: Some(true),
                        blocks: vec![Block::Paragraph {
                            inlines: vec![Inline::Text { text: "一".into() }],
                        }],
                    },
                    ListItem {
                        checked: None,
                        blocks: vec![Block::BlockQuote {
                            blocks: vec![Block::Html {
                                html: "<b>二</b>".into(),
                            }],
                        }],
                    },
                ],
            },
            Block::Table {
                alignments: vec![Alignment::Left, Alignment::Center, Alignment::Right],
                header: vec![
                    vec![Inline::Text { text: "a".into() }],
                    vec![Inline::Text { text: "b".into() }],
                    vec![Inline::Text { text: "c".into() }],
                ],
                rows: vec![vec![
                    vec![Inline::Text { text: "1".into() }],
                    vec![Inline::Text { text: "2".into() }],
                    vec![Inline::Text { text: "3".into() }],
                ]],
            },
            Block::Rule,
        ]
    }

    fn assert_blocks_eq(left: &[Block], right: &[Block]) {
        assert_eq!(format!("{left:?}"), format!("{right:?}"));
    }

    #[test]
    fn blocks_roundtrip_all_variants() {
        let blocks = sample_blocks();
        let encoded = encode_blocks(&blocks).unwrap();
        assert_eq!(&encoded[..4], &MAGIC);
        let decoded = decode_blocks(&encoded).unwrap();
        assert_blocks_eq(&blocks, &decoded);
    }

    #[test]
    fn outline_roundtrip() {
        let outline = vec![
            OutlineItem {
                level: 1,
                anchor: "一".into(),
                title: "一".into(),
            },
            OutlineItem {
                level: 3,
                anchor: "二".into(),
                title: "二".into(),
            },
        ];
        let encoded = encode_outline(&outline).unwrap();
        assert_eq!(decode_outline(&encoded).unwrap(), outline);
    }

    #[test]
    fn malformed_messages_fail_cleanly() {
        assert_eq!(
            decode_blocks(b"BAD!").unwrap_err(),
            ContractError::InvalidMagic
        );
        assert_eq!(
            decode_blocks(&[]).unwrap_err(),
            ContractError::UnexpectedEof
        );
        let mut out = Vec::new();
        begin_message(&mut out, MESSAGE_BLOCKS);
        write_u32(&mut out, 1);
        out.push(99);
        assert_eq!(
            decode_blocks(&out).unwrap_err(),
            ContractError::InvalidTag(99)
        );
    }
}
