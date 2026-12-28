package com.litemd.reader

import org.json.JSONArray
import org.json.JSONObject
import uniffi.litemd_ffi.DocumentHandle

enum class ThemePreference(val key: String) {
    Light("light"),
    Dark("dark"),
    System("system");

    companion object {
        fun fromKey(key: String?): ThemePreference =
            entries.firstOrNull { it.key == key } ?: System
    }
}

data class Preferences(
    val theme: ThemePreference = ThemePreference.System,
    val language: String = "zh-CN",
    val fontSize: Double = 16.0,
    val fontFamily: String = "",
    val lineHeight: Double = 1.7,
    val contentWidth: Double = 800.0,
    val codeHighlight: Boolean = true,
    val autoCheckUpdates: Boolean = true,
) {
    fun toJson(): String = JSONObject()
        .put("theme", theme.key)
        .put("language", language)
        .put("font_size", fontSize)
        .put("font_family", fontFamily)
        .put("line_height", lineHeight)
        .put("content_width", contentWidth)
        .put("code_highlight", codeHighlight)
        .put("auto_check_updates", autoCheckUpdates)
        .toString()
}

data class UpdateInfo(
    val currentVersion: String,
    val latestVersion: String,
    val hasUpdate: Boolean,
    val releaseName: String,
    val releaseNotes: String,
    val releaseUrl: String,
    val publishedAt: String,
    val platform: String,
    val assetName: String?,
    val downloadUrl: String?,
    val assetSize: ULong?,
    val assetSha256: String?,
)

fun parseUpdateInfo(json: String): UpdateInfo {
    val o = JSONObject(json)
    val assetSize = if (!o.has("asset_size") || o.isNull("asset_size")) null else o.optLong("asset_size", 0L).toULong()
    return UpdateInfo(
        currentVersion = o.optString("current_version", ""),
        latestVersion = o.optString("latest_version", ""),
        hasUpdate = o.optBoolean("has_update", false),
        releaseName = o.optString("release_name", ""),
        releaseNotes = o.optString("release_notes", ""),
        releaseUrl = o.optString("release_url", ""),
        publishedAt = o.optString("published_at", ""),
        platform = o.optString("platform", ""),
        assetName = if (!o.has("asset_name") || o.isNull("asset_name")) null else o.getString("asset_name"),
        downloadUrl = if (!o.has("download_url") || o.isNull("download_url")) null else o.getString("download_url"),
        assetSize = assetSize,
        assetSha256 = if (!o.has("asset_sha256") || o.isNull("asset_sha256")) null else o.getString("asset_sha256"),
    )
}

data class UpdateDownloadStatus(
    val state: String,
    val downloaded: ULong,
    val total: ULong?,
    val destination: String,
    val error: String?,
) {
    val progress: Double?
        get() {
            val size = total ?: return null
            if (size == 0uL) return null
            return (downloaded.toDouble() / size.toDouble()).coerceIn(0.0, 1.0)
        }
}

fun parseUpdateDownloadStatus(json: String): UpdateDownloadStatus {
    val o = JSONObject(json)
    return UpdateDownloadStatus(
        state = o.optString("state", ""),
        downloaded = o.optLong("downloaded", 0L).toULong(),
        total = if (!o.has("total") || o.isNull("total")) null else o.optLong("total", 0L).toULong(),
        destination = o.optString("destination", ""),
        error = if (!o.has("error") || o.isNull("error")) null else o.getString("error"),
    )
}

fun parsePreferences(json: String): Preferences {
    val o = JSONObject(json)
    return Preferences(
        theme = ThemePreference.fromKey(o.optString("theme")),
        language = o.optString("language", "zh-CN"),
        fontSize = o.optDouble("font_size", 16.0),
        fontFamily = o.optString("font_family", ""),
        lineHeight = o.optDouble("line_height", 1.7),
        contentWidth = o.optDouble("content_width", 800.0),
        codeHighlight = o.optBoolean("code_highlight", true),
        autoCheckUpdates = o.optBoolean("auto_check_updates", true),
    )
}

data class DocumentMeta(
    val id: String,
    val path: String,
    val title: String,
    val size: Long,
    val modifiedAt: Long,
    val contentHash: String,
)

fun parseDocumentMeta(json: String): DocumentMeta {
    val o = JSONObject(json)
    return DocumentMeta(
        id = o.getString("id"),
        path = o.optString("path", ""),
        title = o.optString("title", ""),
        size = o.optLong("size", 0),
        modifiedAt = o.optLong("modified_at", 0),
        contentHash = o.optString("content_hash", ""),
    )
}

data class OutlineItem(val level: Int, val anchor: String, val title: String)

data class RenderDocument(
    val id: String,
    val blocks: List<Block>,
    val outline: List<OutlineItem>,
)

sealed interface Block

data class HeadingBlock(val level: Int, val anchor: String, val inlines: List<Inline>) : Block
data class ParagraphBlock(val inlines: List<Inline>) : Block
data class CodeBlock(val language: String?, val code: String) : Block
data class ListItem(val checked: Boolean?, val blocks: List<Block>)
data class ListBlock(val ordered: Boolean, val start: Long?, val items: List<ListItem>) : Block
data class BlockQuote(val blocks: List<Block>) : Block
data class TableBlock(
    val alignments: List<String>,
    val header: List<List<Inline>>,
    val rows: List<List<List<Inline>>>,
) : Block
data class HtmlBlock(val html: String) : Block
data object RuleBlock : Block

sealed interface Inline

data class TextInline(val text: String) : Inline
data class EmphasisInline(val children: List<Inline>) : Inline
data class StrongInline(val children: List<Inline>) : Inline
data class StrikeInline(val children: List<Inline>) : Inline
data class CodeInline(val text: String) : Inline
data class LinkInline(val url: String, val children: List<Inline>) : Inline
data class ImageInline(val url: String, val alt: String) : Inline
data object HardBreak : Inline
data object SoftBreak : Inline
data class HtmlInline(val html: String) : Inline

private fun JSONObject.nullableString(key: String): String? =
    if (!has(key) || isNull(key)) null else getString(key)

private fun JSONArray.objects(): List<JSONObject> =
    (0 until length()).map { getJSONObject(it) }

private fun JSONArray.inlineLists(): List<List<Inline>> =
    (0 until length()).map { i ->
        val arr = getJSONArray(i)
        (0 until arr.length()).map { j -> parseInline(arr.getJSONObject(j)) }
    }

private fun parseInline(o: JSONObject): Inline = when (o.getString("type")) {
    "text" -> TextInline(o.getString("text"))
    "emphasis" -> EmphasisInline(o.getJSONArray("children").objects().map(::parseInline))
    "strong" -> StrongInline(o.getJSONArray("children").objects().map(::parseInline))
    "strikethrough" -> StrikeInline(o.getJSONArray("children").objects().map(::parseInline))
    "code" -> CodeInline(o.getString("text"))
    "link" -> LinkInline(o.getString("url"), o.getJSONArray("children").objects().map(::parseInline))
    "image" -> ImageInline(o.getString("url"), o.optString("alt", ""))
    "hard_break" -> HardBreak
    "soft_break" -> SoftBreak
    "html" -> HtmlInline(o.optString("html", ""))
    else -> TextInline("")
}

private fun parseBlock(o: JSONObject): Block = when (o.getString("type")) {
    "heading" -> HeadingBlock(
        level = o.optInt("level", 1),
        anchor = o.optString("anchor", ""),
        inlines = o.getJSONArray("inlines").objects().map(::parseInline),
    )
    "paragraph" -> ParagraphBlock(o.getJSONArray("inlines").objects().map(::parseInline))
    "code_block" -> CodeBlock(o.nullableString("language"), o.optString("code", ""))
    "list" -> ListBlock(
        ordered = o.optBoolean("ordered", false),
        start = if (o.isNull("start")) null else o.optLong("start"),
        items = o.getJSONArray("items").objects().map { item ->
            ListItem(
                checked = if (item.isNull("checked")) null else item.getBoolean("checked"),
                blocks = item.getJSONArray("blocks").objects().map(::parseBlock),
            )
        },
    )
    "block_quote" -> BlockQuote(o.getJSONArray("blocks").objects().map(::parseBlock))
    "table" -> {
        val aligns = o.getJSONArray("alignments")
        TableBlock(
            alignments = (0 until aligns.length()).map { aligns.getString(it) },
            header = o.getJSONArray("header").inlineLists(),
            rows = (0 until o.getJSONArray("rows").length()).map { i ->
                o.getJSONArray("rows").getJSONArray(i).inlineLists()
            },
        )
    }
    "html" -> HtmlBlock(o.optString("html", ""))
    "rule" -> RuleBlock
    else -> ParagraphBlock(emptyList())
}

fun parseBlocks(json: String): List<Block> =
    JSONArray(json).objects().map(::parseBlock)

class LazyBlockList(private val handle: DocumentHandle) : AbstractList<Block>() {
    private val total = handle.blockCount().toInt()
    private val cache = LinkedHashMap<Int, Block>(16, 0.75f, true)
    private val cacheLock = Any()

    override val size: Int get() = total

    override fun get(index: Int): Block {
        if (index !in 0 until total) throw IndexOutOfBoundsException("block index $index out of $total")
        synchronized(cacheLock) {
            cache[index]?.let { return it }
        }
        val block = runCatching {
            parseBlocks(handle.blocksJson(index.toUInt(), 1u)).firstOrNull()
        }.getOrNull() ?: ParagraphBlock(emptyList())
        synchronized(cacheLock) {
            cache[index] = block
            if (cache.size > CACHE_LIMIT) {
                val oldest = cache.keys.iterator()
                if (oldest.hasNext()) {
                    oldest.next()
                    oldest.remove()
                }
            }
        }
        return block
    }

    private companion object {
        const val CACHE_LIMIT = 128
    }
}

fun parseOutlineItem(json: String): OutlineItem? {
    if (json.trim() == "null") return null
    return runCatching {
        val item = JSONObject(json)
        OutlineItem(
            level = item.optInt("level", 1),
            anchor = item.optString("anchor", ""),
            title = item.optString("title", ""),
        )
    }.getOrNull()
}

fun parseOutline(json: String): List<OutlineItem> =
    JSONArray(json).objects().map { item ->
        OutlineItem(
            level = item.optInt("level", 1),
            anchor = item.optString("anchor", ""),
            title = item.optString("title", ""),
        )
    }

/// 目录按页从 Rust 核心读取，避免大文档的数十万标题长期占用 Kotlin 堆。
class LazyOutlineList(private val handle: DocumentHandle) : AbstractList<OutlineItem>() {
    private val pageSize = 64
    private val pageLimit = 8
    private val pages = HashMap<Int, List<OutlineItem>>()
    private val pageOrder = ArrayDeque<Int>()
    private val lock = Any()

    override val size: Int
        get() = handle.outlineCount().toInt()

    override fun get(index: Int): OutlineItem {
        val total = size
        if (index < 0 || index >= total) throw IndexOutOfBoundsException("outline index $index/$total")
        val page = index / pageSize
        synchronized(lock) {
            pages[page]?.let { cached ->
                val offset = index - page * pageSize
                if (offset < cached.size) return cached[offset]
            }
        }
        val start = page * pageSize
        val count = minOf(pageSize, total - start)
        val decoded = parseOutline(
            handle.outlineRangeJson(start.toUInt(), count.toUInt())
        )
        synchronized(lock) {
            if (!pages.containsKey(page)) {
                while (pageOrder.size >= pageLimit) {
                    pages.remove(pageOrder.removeFirst())
                }
                pageOrder.addLast(page)
            }
            pages[page] = decoded
        }
        return decoded[index - start]
    }

    fun chapterNumber(index: Int): Int =
        handle.outlineChapterNumber(index.toUInt()).toInt()
}

fun parseRenderDocument(json: String): RenderDocument {
    val o = JSONObject(json)
    return RenderDocument(
        id = o.optString("id", ""),
        blocks = parseBlocks(o.getJSONArray("blocks").toString()),
        outline = parseOutline(o.getJSONArray("outline").toString()),
    )
}

private fun inlinePlainText(inline: Inline, out: StringBuilder) {
    when (inline) {
        is TextInline -> out.append(inline.text)
        is EmphasisInline -> inline.children.forEach { inlinePlainText(it, out) }
        is StrongInline -> inline.children.forEach { inlinePlainText(it, out) }
        is StrikeInline -> inline.children.forEach { inlinePlainText(it, out) }
        is CodeInline -> out.append(inline.text)
        is LinkInline -> inline.children.forEach { inlinePlainText(it, out) }
        is ImageInline -> out.append(inline.alt)
        HardBreak -> out.append('\n')
        SoftBreak -> out.append(' ')
        is HtmlInline -> out.append(inline.html)
    }
}

fun inlinesPlainText(inlines: List<Inline>): String = buildString {
    inlines.forEach { inlinePlainText(it, this) }
}

fun blockPlainText(block: Block): String = buildString {
    fun appendBlock(b: Block) {
        when (b) {
            is HeadingBlock -> append(inlinesPlainText(b.inlines))
            is ParagraphBlock -> append(inlinesPlainText(b.inlines))
            is CodeBlock -> append(b.code)
            is ListBlock -> b.items.forEach { item ->
                append(if (item.checked == true) "[x] " else if (item.checked == false) "[ ] " else "")
                item.blocks.forEach(::appendBlock)
            }
            is BlockQuote -> b.blocks.forEach(::appendBlock)
            is TableBlock -> {
                b.header.forEach { append(inlinesPlainText(it)); append('\t') }
                b.rows.forEach { row ->
                    row.forEach { append(inlinesPlainText(it)); append('\t') }
                    append('\n')
                }
            }
            is HtmlBlock -> append(b.html)
            RuleBlock -> Unit
        }
    }
    appendBlock(block)
}

/** Rust 返回的搜索偏移是 UTF-8 字节，这里按字节截取后解码。 */
fun utf8Slice(text: String, startByte: Long, endByte: Long): String {
    val bytes = text.toByteArray(Charsets.UTF_8)
    val start = startByte.coerceIn(0, bytes.size.toLong()).toInt()
    val end = endByte.coerceIn(start.toLong(), bytes.size.toLong()).toInt()
    return String(bytes, start, end - start, Charsets.UTF_8)
}

data class SearchMatch(val blockIndex: Int, val start: Long, val end: Long)

fun parseSearchMatches(json: String): List<SearchMatch> {
    val arr = JSONArray(json)
    return (0 until arr.length()).map { i ->
        val o = arr.getJSONObject(i)
        SearchMatch(
            blockIndex = o.optInt("block_index", 0),
            start = o.optLong("start", 0),
            end = o.optLong("end", 0),
        )
    }
}

data class RecentFile(
    val documentId: String,
    val path: String,
    val title: String,
    val lastOpenedAt: Long,
    val pinned: Boolean,
)

fun parseRecentFiles(json: String): List<RecentFile> {
    val arr = JSONObject(json).optJSONArray("entries") ?: JSONArray()
    return (0 until arr.length()).map { i ->
        val o = arr.getJSONObject(i)
        RecentFile(
            documentId = o.getString("document_id"),
            path = o.getString("path"),
            title = o.optString("title", ""),
            lastOpenedAt = o.optLong("last_opened_at", 0),
            pinned = o.optBoolean("pinned", false),
        )
    }
}

data class ReadingProgress(
    val documentId: String,
    val anchor: String?,
    val scrollTop: Double,
    val progressPercent: Double,
    val fileHash: String,
    val updatedAt: Long,
) {
    fun toJson(): String = JSONObject()
        .put("document_id", documentId)
        .put("anchor", anchor ?: JSONObject.NULL)
        .put("scroll_top", scrollTop)
        .put("progress_percent", progressPercent)
        .put("file_hash", fileHash)
        .put("updated_at", updatedAt)
        .toString()
}

private fun parseReadingProgress(o: JSONObject) = ReadingProgress(
    documentId = o.getString("document_id"),
    anchor = o.nullableString("anchor"),
    scrollTop = o.optDouble("scroll_top", 0.0),
    progressPercent = o.optDouble("progress_percent", 0.0),
    fileHash = o.optString("file_hash", ""),
    updatedAt = o.optLong("updated_at", 0),
)

fun parseReadingProgressList(json: String): List<ReadingProgress> {
    val arr = JSONObject(json).optJSONArray("entries") ?: JSONArray()
    return (0 until arr.length()).map { i -> parseReadingProgress(arr.getJSONObject(i)) }
}

fun parseReadingProgressOne(json: String): ReadingProgress = parseReadingProgress(JSONObject(json))

data class Bookmark(
    val id: String,
    val documentId: String,
    val anchor: String?,
    val progressPercent: Double,
    val title: String,
    val createdAt: Long,
) {
    fun toJson(): String = JSONObject()
        .put("id", id)
        .put("document_id", documentId)
        .put("anchor", anchor ?: JSONObject.NULL)
        .put("progress_percent", progressPercent)
        .put("title", title)
        .put("created_at", createdAt)
        .toString()
}

fun parseBookmarks(json: String): List<Bookmark> {
    val arr = JSONObject(json).optJSONArray("items") ?: JSONArray()
    return (0 until arr.length()).map { i ->
        val o = arr.getJSONObject(i)
        Bookmark(
            id = o.optString("id", ""),
            documentId = o.getString("document_id"),
            anchor = o.nullableString("anchor"),
            progressPercent = o.optDouble("progress_percent", 0.0),
            title = o.optString("title", ""),
            createdAt = o.optLong("created_at", 0),
        )
    }
}

data class ReceivedFile(val name: String, val size: Long, val path: String)

data class FolderEntry(
    val name: String,
    val relativePath: String,
    val uri: String,
)

fun parseReceivedFiles(json: String): List<ReceivedFile> {
    val arr = JSONArray(json)
    return (0 until arr.length()).map { i ->
        val o = arr.getJSONObject(i)
        ReceivedFile(
            name = o.optString("name", ""),
            size = o.optLong("size", 0),
            path = o.optString("path", ""),
        )
    }
}
