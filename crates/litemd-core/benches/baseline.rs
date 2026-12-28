use std::hint::black_box;
use std::time::{Duration, Instant};

use litemd_core::{parse_markdown, search_document};

fn section(index: usize) -> String {
    format!(
        r#"## 第 {index} 节 性能基线测试

这是一段用于测试 Markdown 解析性能的正文，包含中文、English、数字 123456 和行内格式。  
需要验证 **加粗**、*斜体*、`inline_code`、~~删除线~~ 与 [链接](https://example.com/{index}) 的解析结果。

- 列表项一
- 列表项二
- 列表项三

> 引用文本：阅读、搜索、定位与进度恢复必须保持稳定。

```rust
fn section_{index}(value: usize) -> usize {{
    value * 2 + {index}
}}
```

| 字段 | 说明 | 示例 |
| --- | --- | --- |
| 文档 | Markdown 文件 | sample.md |
| 目标 | 轻量快速 | 100x |
| 状态 | 基线 | benchmark |

![示例图](image-{index}.png)

"#,
        index = index
    )
}

fn corpus(target_bytes: usize) -> String {
    let mut out = String::with_capacity(target_bytes + 1024);
    out.push_str("# LiteMD 性能基线文档\n\n");
    let mut i = 0;
    while out.len() < target_bytes {
        out.push_str(&section(i));
        i += 1;
    }
    out
}

fn measure<F: FnMut()>(iterations: usize, mut f: F) -> Duration {
    let start = Instant::now();
    for _ in 0..iterations {
        f();
    }
    start.elapsed() / iterations as u32
}

fn main() {
    let sizes = [64 * 1024, 512 * 1024, 2 * 1024 * 1024, 8 * 1024 * 1024];
    println!("size_bytes,blocks,parse_ms,encode_ms,json_bytes,search_ms");

    for size in sizes {
        let source = corpus(size);
        let iterations = if size <= 512 * 1024 { 10 } else { 3 };

        let parse = measure(iterations, || {
            black_box(parse_markdown("benchmark", black_box(&source)));
        });
        let document = parse_markdown("benchmark", &source);
        let encoded = measure(iterations, || {
            black_box(serde_json::to_string(black_box(&document)).expect("encode render document"));
        });
        let json_bytes = serde_json::to_string(&document)
            .expect("encode render document")
            .len();
        let search = measure(iterations, || {
            black_box(search_document(black_box(&document), "性能基线", true));
        });
        println!(
            "{},{},{:.3},{:.3},{},{:.3}",
            source.len(),
            document.blocks.len(),
            parse.as_secs_f64() * 1000.0,
            encoded.as_secs_f64() * 1000.0,
            json_bytes,
            search.as_secs_f64() * 1000.0
        );
    }
}
