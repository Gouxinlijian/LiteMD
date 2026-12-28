use litemd_core::{RenderDocument, parse_markdown};

#[test]
fn golden_document_matches_fixture() {
    let source = include_str!("fixtures/golden.md");
    let expected: RenderDocument = serde_json::from_str(include_str!("fixtures/golden.json"))
        .expect("golden JSON must be valid RenderDocument");
    let actual = parse_markdown("golden", source);
    assert_eq!(actual, expected, "Markdown render model changed");
}
