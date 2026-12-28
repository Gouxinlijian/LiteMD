import uniffi.litemd_ffi.coreVersion
import uniffi.litemd_ffi.parseMarkdownJson
import uniffi.litemd_ffi.renderBlocksJson

fun main() {
    val documentJson = parseMarkdownJson(
        "smoke",
        "# 标题\n\nHello **world**\n\n- [x] done\n",
    )
    check(documentJson.contains("\"anchor\":\"标题\"")) { "missing heading anchor: $documentJson" }
    check(documentJson.contains("\"strong\"")) { "missing strong inline" }

    val blocksJson = renderBlocksJson(documentJson, 0u, 1u)
    check(blocksJson.startsWith("[")) { "unexpected blocks json: $blocksJson" }

    println("LiteMD Kotlin UniFFI smoke OK (core ${coreVersion()})")
}
