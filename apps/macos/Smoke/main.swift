import Foundation

let source = """
# 标题

Hello **world** and *rust* [link](https://example.com)

- [x] done
- [ ] todo
"""

do {
    let documentJson = try parseMarkdownJson(documentId: "smoke", source: source)
    guard documentJson.contains("\"anchor\":\"标题\"") else {
        fatalError("missing heading anchor in \(documentJson)")
    }
    guard documentJson.contains("\"strong\"") else {
        fatalError("missing strong inline in \(documentJson)")
    }
    let blocksJson = try renderBlocksJson(documentJson: documentJson, start: 0, count: 2)
    guard blocksJson.hasPrefix("[") else {
        fatalError("unexpected blocks json: \(blocksJson)")
    }
    print("LiteMD FFI smoke OK (core \(coreVersion()))")
    print(documentJson)
} catch {
    fatalError("FFI smoke failed: \(error)")
}
