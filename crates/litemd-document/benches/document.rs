use std::hint::black_box;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use litemd_core::parse_markdown;
use litemd_document::{Document, StreamingDocument};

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
    println!("size_bytes,blocks,full_parse_ms,index_ms,window20_ms");
    for size in sizes {
        let source = corpus(size);
        let iterations = if size <= 512 * 1024 { 10 } else { 3 };
        let full = measure(iterations, || {
            black_box(parse_markdown("bench", black_box(&source)));
        });
        let index = measure(iterations, || {
            black_box(Document::from_source("bench", black_box(source.clone())).expect("index"));
        });
        let document = Document::from_source("bench", &source).expect("index");
        let window = measure(iterations, || {
            black_box(document.blocks_in_range(0, 20));
        });
        println!(
            "{},{},{:.3},{:.3},{:.3}",
            source.len(),
            document.block_count(),
            full.as_secs_f64() * 1000.0,
            index.as_secs_f64() * 1000.0,
            window.as_secs_f64() * 1000.0
        );
    }

    println!("stream_size_bytes,blocks,open_first_ms,full_ms");
    for size in [8 * 1024 * 1024, 100 * 1024 * 1024] {
        let source = corpus(size);
        let path =
            std::env::temp_dir().join(format!("litemd-bench-{}-{size}.md", std::process::id()));
        std::fs::write(&path, &source).expect("write bench file");
        let start = Instant::now();
        let stream = StreamingDocument::open("bench", &path).expect("stream open");
        black_box(stream.block(0));
        let open_first = start.elapsed();
        let full_start = Instant::now();
        assert!(
            stream.wait_for_index(Duration::from_secs(60)),
            "index timeout"
        );
        let full = full_start.elapsed();
        println!(
            "{},{},{:.3},{:.3}",
            source.len(),
            stream.block_count(),
            open_first.as_secs_f64() * 1000.0,
            full.as_secs_f64() * 1000.0
        );
        drop(stream);
        std::fs::remove_file(&path).expect("remove bench file");
    }

    println!("stats_size_bytes,meta_ms,word_count_ms");
    for size in [8 * 1024 * 1024, 100 * 1024 * 1024] {
        let path =
            std::env::temp_dir().join(format!("litemd-stats-{}-{size}.md", std::process::id()));
        std::fs::write(&path, corpus(size)).expect("write stats file");
        let document = Document::open("bench", &path).expect("open stats file");
        let meta = measure(1, || {
            black_box(document.meta(path.to_string_lossy(), 0));
        });
        let word_count = measure(1, || {
            black_box(document.word_count());
        });
        println!(
            "{},{:.3},{:.3}",
            document.len(),
            meta.as_secs_f64() * 1000.0,
            word_count.as_secs_f64() * 1000.0
        );
        drop(document);
        std::fs::remove_file(&path).expect("remove stats file");
    }

    println!(
        "stream_stats_size_bytes,open_ms,first_meta_ms,first_word_count_ms,index_ms,full_meta_ms,full_word_count_ms,hash_len,word_count"
    );
    let size = 100 * 1024 * 1024;
    let path = std::env::temp_dir().join(format!(
        "litemd-stream-stats-{}-{size}.md",
        std::process::id()
    ));
    std::fs::write(&path, corpus(size)).expect("write stream stats file");
    let start = Instant::now();
    let stream = StreamingDocument::open("bench", &path).expect("open stream stats file");
    let open = start.elapsed();
    let first_meta = measure(1, || {
        black_box(stream.meta(path.to_string_lossy(), 0));
    });
    let first_word_count = measure(1, || {
        black_box(stream.word_count());
    });
    let index_start = Instant::now();
    assert!(
        stream.wait_for_index(Duration::from_secs(60)),
        "index timeout"
    );
    let index = index_start.elapsed();
    let full_meta = measure(1, || {
        black_box(stream.meta(path.to_string_lossy(), 0));
    });
    let full_word_count = measure(1, || {
        black_box(stream.word_count());
    });
    let meta = stream.meta(path.to_string_lossy(), 0);
    println!(
        "{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{},{}",
        stream.len(),
        open.as_secs_f64() * 1000.0,
        first_meta.as_secs_f64() * 1000.0,
        first_word_count.as_secs_f64() * 1000.0,
        index.as_secs_f64() * 1000.0,
        full_meta.as_secs_f64() * 1000.0,
        full_word_count.as_secs_f64() * 1000.0,
        meta.content_hash.len(),
        stream.word_count()
    );
    drop(stream);
    std::fs::remove_file(&path).expect("remove stream stats file");

    println!("search_size_bytes,query,first_match_ms,total_ms,matches");
    let path = std::env::temp_dir().join(format!(
        "litemd-search-stats-{}-{size}.md",
        std::process::id()
    ));
    std::fs::write(&path, corpus(size)).expect("write search file");
    let stream = StreamingDocument::open("bench", &path).expect("open search file");
    assert!(
        stream.wait_for_index(Duration::from_secs(60)),
        "search index timeout"
    );
    for query in ["English", "第 5000 节"] {
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let mut first_match = None;
        let mut matches = 0usize;
        stream.search_cancellable(query, false, &cancel, |_| {
            if first_match.is_none() {
                first_match = Some(started.elapsed());
            }
            matches += 1;
            true
        });
        let total = started.elapsed();
        println!(
            "{},{},{:.3},{:.3},{}",
            stream.len(),
            query,
            first_match.map_or(f64::NAN, |duration| duration.as_secs_f64() * 1000.0),
            total.as_secs_f64() * 1000.0,
            matches
        );
    }
    drop(stream);
    std::fs::remove_file(&path).expect("remove search file");
}
