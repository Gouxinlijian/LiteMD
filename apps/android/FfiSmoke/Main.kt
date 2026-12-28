import uniffi.litemd_ffi.coreVersion
import uniffi.litemd_ffi.documentFromSource
import uniffi.litemd_ffi.documentFromSourceStreaming
import uniffi.litemd_ffi.documentSearchStart
import uniffi.litemd_ffi.layoutNew
import uniffi.litemd_ffi.storageAddBookmarkJson
import uniffi.litemd_ffi.storagePreferencesJson
import uniffi.litemd_ffi.storageSavePreferencesJson
import uniffi.litemd_ffi.updateDownloadStart
import java.io.File
import java.util.UUID

fun main() {
    val source = "# 标题\n\nHello **world**\n\n- [x] done\n"
    val handle = documentFromSource("smoke", source)
    try {
        check(handle.blockCount() == 3u) { "unexpected lazy block count: ${handle.blockCount()}" }
        check(handle.blocksJson(0u, 1u).startsWith("[")) { "unexpected lazy block json" }
        check(handle.outlineJson().contains("标题")) { "missing lazy outline" }
        check(handle.searchJson("Hello", false).contains("block_index")) { "missing lazy search result" }
        val binaryBlocks = handle.blocksBinary(0u, 1u)
        check(binaryBlocks.size >= 10 && binaryBlocks.copyOfRange(0, 4).contentEquals("LMD2".toByteArray())) {
            "missing binary blocks header"
        }
        val binaryOutline = handle.outlineBinary()
        check(binaryOutline.size >= 10 && binaryOutline.copyOfRange(0, 4).contentEquals("LMD2".toByteArray())) {
            "missing binary outline header"
        }
    } finally {
        handle.destroy()
    }
    val streaming = documentFromSourceStreaming("smoke", source)
    try {
        check(streaming.blockCount() == 3u) { "unexpected streaming block count: ${streaming.blockCount()}" }
        check(streaming.isFullyIndexed()) { "small source streaming index did not complete" }
        check(streaming.blocksBinary(0u, 1u).copyOfRange(0, 4).contentEquals("LMD2".toByteArray())) {
            "missing streaming binary blocks header"
        }
        val search = documentSearchStart(streaming, "Hello", false)
        try {
            check(search.nextBatchJson(16u, 1000u).contains("block_index")) {
                "missing incremental search result"
            }
            while (!search.isDone()) {
                search.nextBatchJson(16u, 1000u)
            }
        } finally {
            search.destroy()
        }
    } finally {
        streaming.destroy()
    }

    val layout = layoutNew(3u, 24f)
    try {
        layout.setHeights(0u, listOf(10f, 20f))
        check(layout.blockCount() == 3u) { "unexpected layout block count" }
        check(layout.totalHeight() == 54.0) { "unexpected layout total height" }
        check(layout.height(1u) == 20.0) { "unexpected layout block height" }
        check(layout.blockAtOffset(15.0) == 1u) { "unexpected layout block lookup" }
        check(layout.visibleRangeJson(0.0, 30.0).contains("\"end\":2")) {
            "unexpected layout visible range"
        }
        layout.resize(4u)
    } finally {
        layout.destroy()
    }

    val root = File(System.getProperty("java.io.tmpdir"), "litemd-smoke-${UUID.randomUUID()}").absolutePath
    try {
        val preferences = storagePreferencesJson(root)
        storageSavePreferencesJson(root, preferences)
        check(storagePreferencesJson(root).contains("font_size")) { "missing storage roundtrip" }
        val bookmark = storageAddBookmarkJson(
            root,
            """{"id":"","document_id":"smoke","anchor":"标题","progress_percent":10,"title":"书签","created_at":1}""",
        )
        check(bookmark.contains("document_id")) { "missing bookmark: $bookmark" }
    } finally {
        File(root).deleteRecursively()
    }

    val updateRoot = File(System.getProperty("java.io.tmpdir"), "litemd-update-${UUID.randomUUID()}").absolutePath
    try {
        check(File(updateRoot).mkdirs()) { "unable to create update smoke directory" }
        val destination = File(updateRoot, "LiteMD.dmg")
        val payload = "update payload".toByteArray()
        File(destination.path + ".part").writeBytes(payload)
        File(destination.path + ".part.meta").writeText(
            """{"url":"http://127.0.0.1:1/unused","etag":null,"total":${payload.size}}""",
        )
        val download = updateDownloadStart(
            "http://127.0.0.1:1/unused",
            destination.path,
            null,
            payload.size.toULong(),
            true,
        )
        try {
            val deadline = System.currentTimeMillis() + 5000
            while (!download.isDone()) {
                check(System.currentTimeMillis() < deadline) { "update download timeout" }
                Thread.sleep(5)
            }
            check(download.statusJson().contains("\"state\":\"completed\"")) {
                "unexpected update download status"
            }
            check(destination.readBytes().contentEquals(payload)) { "update destination mismatch" }
        } finally {
            download.destroy()
        }
    } finally {
        File(updateRoot).deleteRecursively()
    }

    println("LiteMD Kotlin UniFFI smoke OK (core ${coreVersion()})")
}
