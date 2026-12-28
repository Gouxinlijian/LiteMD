use litemd_core::parse_markdown;
use litemd_document::Document;

#[test]
fn indexed_blocks_and_outline_match_golden_core_output() {
    let source = include_str!("../../litemd-core/tests/fixtures/golden.md");
    let expected = parse_markdown("golden", source);
    let document = Document::from_source("golden", source).unwrap();

    assert_eq!(document.block_count(), expected.blocks.len());
    assert_eq!(document.outline(), expected.outline.as_slice());
    assert_eq!(
        document.blocks_in_range(0, document.block_count()),
        expected.blocks
    );
}
