import Foundation

let source = """
# 标题

Hello **world** and *rust* [link](https://example.com)

- [x] done
- [ ] todo
"""

do {
    let handle = try documentFromSource(documentId: "smoke", source: source)
    guard handle.blockCount() == 3 else {
        fatalError("unexpected lazy block count: \(handle.blockCount())")
    }
    guard try handle.blocksJson(start: 0, count: 1).hasPrefix("[") else {
        fatalError("unexpected lazy block json")
    }
    guard try handle.outlineJson().contains("标题") else {
        fatalError("missing lazy outline")
    }
    guard try handle.searchJson(query: "Hello", caseSensitive: false).contains("block_index") else {
        fatalError("missing lazy search result")
    }
    let binaryBlocks = try handle.blocksBinary(start: 0, count: 1)
    guard binaryBlocks.count >= 10, Array(binaryBlocks.prefix(4)) == Array("LMD2".utf8) else {
        fatalError("missing binary blocks header")
    }
    let binaryOutline = try handle.outlineBinary()
    guard binaryOutline.count >= 10, Array(binaryOutline.prefix(4)) == Array("LMD2".utf8) else {
        fatalError("missing binary outline header")
    }
    let streaming = try documentFromSourceStreaming(documentId: "smoke", source: source)
    guard streaming.blockCount() == 3, streaming.isFullyIndexed() else {
        fatalError("streaming handle did not complete small source")
    }
    guard try streaming.blocksBinary(start: 0, count: 1).prefix(4) == Data("LMD2".utf8) else {
        fatalError("missing streaming binary blocks header")
    }
    let search = try documentSearchStart(handle: streaming, query: "Hello", caseSensitive: false)
    guard try search.nextBatchJson(maxResults: 16, timeoutMs: 1000).contains("block_index") else {
        fatalError("missing incremental search result")
    }
    while !search.isDone() {
        _ = try search.nextBatchJson(maxResults: 16, timeoutMs: 1000)
    }
    let layout = try layoutNew(blockCount: 3, defaultHeight: 24)
    try layout.setHeights(start: 0, heights: [10, 20])
    guard layout.blockCount() == 3, layout.totalHeight() == 54, layout.height(index: 1) == 20 else {
        fatalError("unexpected layout state")
    }
    guard layout.blockAtOffset(offset: 15) == 1 else {
        fatalError("unexpected layout block lookup")
    }
    guard try layout.visibleRangeJson(scrollTop: 0, viewport: 30).contains("\"end\":2") else {
        fatalError("unexpected layout visible range")
    }
    try layout.resize(blockCount: 4)
    let root = NSTemporaryDirectory() + "litemd-smoke-" + UUID().uuidString
    defer { try? FileManager.default.removeItem(atPath: root) }
    let preferences = try storagePreferencesJson(root: root)
    try storageSavePreferencesJson(root: root, preferencesJson: preferences)
    guard try storagePreferencesJson(root: root).contains("font_size") else {
        fatalError("missing storage roundtrip")
    }
    _ = try storageAddBookmarkJson(
        root: root,
        bookmarkJson: #"{"id":"","document_id":"smoke","anchor":"标题","progress_percent":10,"title":"书签","created_at":1}"#
    )
    let updateRoot = NSTemporaryDirectory() + "litemd-update-" + UUID().uuidString
    try FileManager.default.createDirectory(atPath: updateRoot, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(atPath: updateRoot) }
    let destination = updateRoot + "/LiteMD.dmg"
    let payload = Data("update payload".utf8)
    try payload.write(to: URL(fileURLWithPath: destination + ".part"))
    let metadata = "{\"url\":\"http://127.0.0.1:1/unused\",\"etag\":null,\"total\":\(payload.count)}"
    try metadata.write(toFile: destination + ".part.meta", atomically: true, encoding: .utf8)
    let download = updateDownloadStart(
        url: "http://127.0.0.1:1/unused",
        destination: destination,
        expectedSha256: nil,
        expectedSize: UInt64(payload.count),
        resume: true
    )
    let deadline = Date().addingTimeInterval(5)
    while !download.isDone() {
        guard Date() < deadline else {
            fatalError("update download timeout")
        }
        Thread.sleep(forTimeInterval: 0.005)
    }
    guard try download.statusJson().contains("\"state\":\"completed\"") else {
        fatalError("unexpected update download status")
    }
    guard try Data(contentsOf: URL(fileURLWithPath: destination)) == payload else {
        fatalError("update destination mismatch")
    }
    print("LiteMD FFI smoke OK (core \(coreVersion()))")
} catch {
    fatalError("FFI smoke failed: \(error)")
}
