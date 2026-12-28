package com.litemd.reader

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.litemd_ffi.DownloadHandle
import uniffi.litemd_ffi.DocumentHandle
import uniffi.litemd_ffi.SearchHandle
import uniffi.litemd_ffi.TransferService
import uniffi.litemd_ffi.coreVersion
import uniffi.litemd_ffi.documentOpenStreaming
import uniffi.litemd_ffi.documentSearchStart
import uniffi.litemd_ffi.storageAddBookmarkJson
import uniffi.litemd_ffi.storageBookmarksJson
import uniffi.litemd_ffi.storagePreferencesJson
import uniffi.litemd_ffi.storageReadingProgressJson
import uniffi.litemd_ffi.storageRecentFilesJson
import uniffi.litemd_ffi.storageRecordRecent
import uniffi.litemd_ffi.storageRemoveBookmark
import uniffi.litemd_ffi.storageRemoveRecent
import uniffi.litemd_ffi.storageSavePreferencesJson
import uniffi.litemd_ffi.storageToggleRecentPin
import uniffi.litemd_ffi.storageUpsertReadingProgressJson
import uniffi.litemd_ffi.updateDownloadStart
import uniffi.litemd_ffi.updateInfoJson
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

enum class Screen { Library, Reader, Settings, Transfer }

enum class ReaderSheet { None, Outline, Search, Bookmarks }

data class RestoreTarget(val anchor: String?, val percent: Double)

private data class LoadedDoc(
    val handle: DocumentHandle,
    val document: RenderDocument,
    val meta: DocumentMeta,
    val restore: RestoreTarget?,
    val pendingRestore: ReadingProgress?,
    val displayName: String,
    val modifiedAt: ULong,
    val cacheFile: File?,
)

class LiteMdController(context: Context) {
    private val appContext = context.applicationContext
    private val root = File(appContext.filesDir, "litemd").apply { mkdirs() }.absolutePath
    private val transferInbox = File(appContext.filesDir, "transfer-inbox").apply { mkdirs() }.absolutePath
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val folderPrefs by lazy {
        appContext.getSharedPreferences("litemd_folders", Context.MODE_PRIVATE)
    }
    private val updatePrefs by lazy {
        appContext.getSharedPreferences("litemd_update", Context.MODE_PRIVATE)
    }
    private var openJob: Job? = null
    private var indexRefreshJob: Job? = null
    private var openedCacheFile: File? = null
    private var searchJob: Job? = null
    private var searchGeneration = 0
    private var transferPollJob: Job? = null

    var screen by mutableStateOf(Screen.Library)
    var prefs by mutableStateOf(Preferences())
        private set
    var recentFiles by mutableStateOf<List<RecentFile>>(emptyList())
        private set
    var progressList by mutableStateOf<List<ReadingProgress>>(emptyList())
        private set
    var bookmarks by mutableStateOf<List<Bookmark>>(emptyList())
        private set
    var document by mutableStateOf<RenderDocument?>(null)
        private set
    var meta by mutableStateOf<DocumentMeta?>(null)
        private set
    var currentDocumentPath by mutableStateOf<String?>(null)
        private set
    var restoreTarget by mutableStateOf<RestoreTarget?>(null)
        private set
    var readerSheet by mutableStateOf(ReaderSheet.None)
    var searchQuery by mutableStateOf("")
        private set
    var searchMatches by mutableStateOf<List<SearchMatch>>(emptyList())
        private set
    var notice by mutableStateOf<String?>(null)
    var transferRunning by mutableStateOf(false)
        private set
    var transferUrl by mutableStateOf<String?>(null)
        private set
    var transferReceived by mutableStateOf<List<ReceivedFile>>(emptyList())
        private set
    var folderTreeUri by mutableStateOf<String?>(null)
        private set
    var folderName by mutableStateOf<String?>(null)
        private set
    var folderEntries by mutableStateOf<List<FolderEntry>>(emptyList())
        private set
    var folderLoading by mutableStateOf(false)
        private set
    var updateChecking by mutableStateOf(false)
        private set
    var updateDownloading by mutableStateOf(false)
        private set
    var updateDownloadProgress by mutableStateOf<Double?>(null)
        private set
    var availableUpdate by mutableStateOf<UpdateInfo?>(null)
        private set
    var showUpdateDialog by mutableStateOf(false)

    fun takeRestoreTarget(): RestoreTarget? {
        val target = restoreTarget
        restoreTarget = null
        return target
    }

    private var transferService: TransferService? = null
    private var documentHandle: DocumentHandle? = null
    private var lastSavedPercent = -1.0
    private var lastSavedAnchor: String? = null
    private var pendingRestoreEntry: ReadingProgress? = null
    private var restoreDeferred = false

    init {
        cleanupReaderCache()
        loadStores()
        restoreFolder()
        maybeAutoCheckForUpdates()
    }

    val coreVersionLabel: String
        get() = runCatching { coreVersion() }.getOrDefault("")

    private fun notify(text: String) {
        notice = text
    }

    private fun cleanupReaderCache() {
        // 进程重启后不会有活跃文档持有 mmap，清理上次遗留的 content URI 临时副本。
        File(appContext.cacheDir, "reader-open")
            .listFiles()
            ?.forEach { runCatching { it.delete() } }
    }

    private fun loadStores() {
        try {
            prefs = parsePreferences(storagePreferencesJson(root))
        } catch (t: Throwable) {
            prefs = Preferences()
        }
        UiLanguage.code = prefs.language
        try {
            progressList = parseReadingProgressList(storageReadingProgressJson(root))
        } catch (_: Throwable) {
            progressList = emptyList()
        }
        try {
            recentFiles = parseRecentFiles(storageRecentFilesJson(root))
        } catch (_: Throwable) {
            recentFiles = emptyList()
        }
        try {
            bookmarks = parseBookmarks(storageBookmarksJson(root))
        } catch (_: Throwable) {
            bookmarks = emptyList()
        }
    }

    private fun reloadRecent() {
        recentFiles = runCatching { parseRecentFiles(storageRecentFilesJson(root)) }.getOrDefault(emptyList())
    }

    private fun reloadBookmarks() {
        bookmarks = runCatching { parseBookmarks(storageBookmarksJson(root)) }.getOrDefault(emptyList())
    }

    private fun reloadProgress() {
        progressList = runCatching { parseReadingProgressList(storageReadingProgressJson(root)) }.getOrDefault(emptyList())
    }

    private fun queryDisplayName(uri: Uri): String {
        if (uri.scheme == "file" || uri.scheme == null) {
            return uri.lastPathSegment?.substringAfterLast('/') ?: tr("未命名.md")
        }
        return try {
            appContext.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) cursor.getString(0) else null
            } ?: uri.lastPathSegment ?: tr("未命名.md")
        } catch (_: Throwable) {
            uri.lastPathSegment ?: tr("未命名.md")
        }
    }

    fun openUri(uri: Uri, persist: Boolean = true) {
        if (persist && uri.scheme == "content") {
            runCatching {
                appContext.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
        }
        val displayName = queryDisplayName(uri)
        openInternal(uri.toString(), displayName, uri)
    }

    fun openPath(file: File) {
        openUri(Uri.fromFile(file), persist = false)
    }

    fun pickFolderTree(uri: Uri) {
        val newValue = uri.toString()
        val previous = folderTreeUri
        if (previous != null && previous != newValue) {
            runCatching {
                appContext.contentResolver.releasePersistableUriPermission(
                    Uri.parse(previous),
                    Intent.FLAG_GRANT_READ_URI_PERMISSION,
                )
            }
        }
        val persisted = runCatching {
            appContext.contentResolver.takePersistableUriPermission(
                uri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION,
            )
        }.isSuccess
        folderTreeUri = newValue
        if (persisted) {
            folderPrefs.edit().putString("tree_uri", newValue).apply()
        } else {
            folderPrefs.edit().remove("tree_uri").apply()
        }
        scanFolder(uri)
    }

    fun clearFolder() {
        val current = folderTreeUri
        folderTreeUri = null
        folderName = null
        folderEntries = emptyList()
        folderLoading = false
        folderPrefs.edit().remove("tree_uri").apply()
        if (current != null) {
            runCatching {
                appContext.contentResolver.releasePersistableUriPermission(
                    Uri.parse(current),
                    Intent.FLAG_GRANT_READ_URI_PERMISSION,
                )
            }
        }
    }

    fun refreshFolder() {
        folderTreeUri?.let { scanFolder(Uri.parse(it)) }
    }

    fun openFolderEntry(entry: FolderEntry) {
        openUri(Uri.parse(entry.uri), persist = false)
    }

    private fun restoreFolder() {
        val saved = folderPrefs.getString("tree_uri", null) ?: return
        val uri = Uri.parse(saved)
        val granted = runCatching {
            appContext.contentResolver.persistedUriPermissions.any {
                it.uri == uri && it.isReadPermission
            }
        }.getOrDefault(false)
        if (!granted) {
            folderPrefs.edit().remove("tree_uri").apply()
            return
        }
        folderTreeUri = saved
        scanFolder(uri)
    }

    private fun scanFolder(uri: Uri) {
        val target = uri.toString()
        folderLoading = true
        scope.launch {
            try {
                val (name, entries) = withContext(Dispatchers.IO) { scanFolderTree(uri) }
                if (folderTreeUri == target) {
                    folderName = name
                    folderEntries = entries
                }
            } catch (c: CancellationException) {
                throw c
            } catch (t: Throwable) {
                if (folderTreeUri == target) {
                    folderName = null
                    folderEntries = emptyList()
                }
                notify(tr("读取文件夹失败：%s", t.message ?: t))
            } finally {
                if (folderTreeUri == target) folderLoading = false
            }
        }
    }

    private fun scanFolderTree(treeUri: Uri): Pair<String, List<FolderEntry>> {
        val treeDocId = DocumentsContract.getTreeDocumentId(treeUri)
        val rootDocUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, treeDocId)
        val rootName = queryDisplayName(rootDocUri).ifBlank { tr("文件夹") }
        val entries = mutableListOf<FolderEntry>()
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
        )
        fun visit(parentId: String, relative: String, depth: Int) {
            if (depth > 5 || entries.size >= 200) return
            val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentId)
            appContext.contentResolver.query(childrenUri, projection, null, null, null)?.use { cursor ->
                while (cursor.moveToNext()) {
                    if (entries.size >= 200) return
                    val id = cursor.getString(0) ?: continue
                    val name = cursor.getString(1) ?: continue
                    val mime = cursor.getString(2) ?: ""
                    val rel = if (relative.isEmpty()) name else "$relative/$name"
                    if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                        visit(id, rel, depth + 1)
                    } else if (isMarkdownDocument(name)) {
                        entries.add(
                            FolderEntry(
                                name = name,
                                relativePath = rel,
                                uri = DocumentsContract.buildDocumentUriUsingTree(treeUri, id).toString(),
                            ),
                        )
                    }
                }
            }
        }
        visit(treeDocId, "", 0)
        return rootName to entries.sortedBy { it.relativePath.lowercase() }
    }

    private fun isMarkdownDocument(name: String): Boolean {
        val lower = name.lowercase()
        return lower.endsWith(".md") ||
            lower.endsWith(".markdown") ||
            lower.endsWith(".mdown") ||
            lower.endsWith(".mkd") ||
            lower.endsWith(".txt")
    }

    fun openRecent(entry: RecentFile) {
        val uri = Uri.parse(entry.path)
        openUri(uri, persist = false)
    }

    fun openShared(uri: Uri) {
        openJob?.cancel()
        openJob = scope.launch {
            try {
                val copied = withContext(Dispatchers.IO) { copySharedFile(uri) }
                loadAndOpen(Uri.fromFile(copied).toString(), copied.name, Uri.fromFile(copied))
            } catch (c: CancellationException) {
                throw c
            } catch (t: Throwable) {
                notify(tr("导入失败：%s", t.message ?: t))
            }
        }
    }

    fun importSharedText(text: String) {
        if (text.isBlank()) return
        openJob?.cancel()
        openJob = scope.launch {
            try {
                val copied = withContext(Dispatchers.IO) { writeSharedText(text) }
                loadAndOpen(Uri.fromFile(copied).toString(), copied.name, Uri.fromFile(copied))
            } catch (c: CancellationException) {
                throw c
            } catch (t: Throwable) {
                notify(tr("导入失败：%s", t.message ?: t))
            }
        }
    }

    private fun sharedInbox(): File =
        File(appContext.filesDir, "shared-inbox").apply { mkdirs() }

    private fun safeSharedName(raw: String): String {
        val cleaned = raw.map { ch ->
            if (ch.code < 32 || ch in "\\/:*?\"<>|") '_' else ch
        }.joinToString("").trim().take(120)
        val fallback = cleaned.ifBlank { "shared.md" }
        return if (fallback.startsWith(".")) "_$fallback" else fallback
    }

    private fun uniqueFile(dir: File, name: String): File {
        val dot = name.lastIndexOf('.')
        val base = if (dot > 0) name.substring(0, dot) else name
        val ext = if (dot > 0) name.substring(dot) else ""
        var candidate = File(dir, name)
        var index = 1
        while (candidate.exists()) {
            candidate = File(dir, "$base-$index$ext")
            index++
        }
        return candidate
    }

    private fun copySharedFile(uri: Uri): File {
        val target = uniqueFile(sharedInbox(), safeSharedName(queryDisplayName(uri)))
        appContext.contentResolver.openInputStream(uri)?.use { input ->
            target.outputStream().use { output -> input.copyTo(output) }
        } ?: throw IllegalStateException(tr("无法读取分享的文件"))
        return target
    }

    private fun writeSharedText(text: String): File {
        val stamp = java.text.SimpleDateFormat("yyyyMMdd-HHmmss", java.util.Locale.US)
            .format(java.util.Date())
        val target = uniqueFile(sharedInbox(), "shared-$stamp.md")
        target.writeText(text, Charsets.UTF_8)
        return target
    }

    private fun openInternal(path: String, displayName: String, uri: Uri) {
        openJob?.cancel()
        openJob = scope.launch { loadAndOpen(path, displayName, uri) }
    }

    private suspend fun loadAndOpen(path: String, displayName: String, uri: Uri) {
        try {
            indexRefreshJob?.cancel()
            val loaded = withContext(Dispatchers.IO) {
                val nowMs = System.currentTimeMillis().toULong()
                var cacheFile: File? = null
                var handle: DocumentHandle? = null
                try {
                    val openPath = if (uri.scheme == "file" || uri.scheme == null) {
                        uri.path ?: File(path).absolutePath
                    } else {
                        // content URI 先流式拷贝到应用缓存，再交给 Rust mmap，避免把整篇源码读成 Kotlin String。
                        val dir = File(appContext.cacheDir, "reader-open").apply { mkdirs() }
                        val target = File(dir, "doc-${System.nanoTime()}.md")
                        cacheFile = target
                        appContext.contentResolver.openInputStream(uri)?.use { input ->
                            target.outputStream().use { output -> input.copyTo(output, 64 * 1024) }
                        } ?: throw IllegalStateException(tr("无法读取该文件"))
                        target.absolutePath
                    }
                    val opened = documentOpenStreaming(path, openPath)
                    handle = opened
                    val document = RenderDocument(
                        id = path,
                        blocks = LazyBlockList(opened),
                        outline = LazyOutlineList(opened),
                    )
                    val meta = parseDocumentMeta(opened.metaJson(displayName, nowMs))
                    val progress = progressList.firstOrNull { it.documentId == meta.id }
                    val fullyIndexed = opened.isFullyIndexed()
                    val restore = if (fullyIndexed) progress?.let {
                        if (it.fileHash == meta.contentHash) {
                            RestoreTarget(it.anchor, it.progressPercent)
                        } else {
                            RestoreTarget(null, it.progressPercent)
                        }
                    } else null
                    // 预览索引的块数量远小于全量索引，必须等后台索引完成后再按百分比/块号恢复。
                    val pendingRestore = if (fullyIndexed) null else progress
                    LoadedDoc(opened, document, meta, restore, pendingRestore, displayName, nowMs, cacheFile)
                } catch (t: Throwable) {
                    handle?.destroy()
                    cacheFile?.delete()
                    throw t
                }
            }
            val previousHandle = documentHandle
            val previousCacheFile = openedCacheFile
            documentHandle = loaded.handle
            openedCacheFile = loaded.cacheFile
            document = loaded.document
            meta = loaded.meta
            currentDocumentPath = path
            restoreTarget = loaded.restore
            readerSheet = ReaderSheet.None
            cancelSearch()
            searchQuery = ""
            pendingRestoreEntry = loaded.pendingRestore
            restoreDeferred = loaded.pendingRestore != null
            lastSavedPercent = loaded.restore?.percent ?: loaded.pendingRestore?.progressPercent ?: 0.0
            lastSavedAnchor = loaded.restore?.anchor
            runCatching {
                storageRecordRecent(root, loaded.meta.id, path, loaded.meta.title, System.currentTimeMillis().toULong())
            }.onFailure { notify(tr("记录最近文件失败：%s", it.message ?: it.toString())) }
            reloadRecent()
            screen = Screen.Reader
            scope.launch {
                delay(250)
                previousHandle?.destroy()
                previousCacheFile?.delete()
            }
            startIndexRefresh(loaded)
        } catch (c: CancellationException) {
            throw c
        } catch (t: Throwable) {
            notify(tr("打开失败：%s", t.message ?: t))
        }
    }

    private fun startIndexRefresh(loaded: LoadedDoc) {
        val handle = loaded.handle
        if (handle.isFullyIndexed()) return
        indexRefreshJob?.cancel()
        indexRefreshJob = scope.launch {
            while (isActive && !handle.isFullyIndexed()) {
                delay(50)
            }
            if (!isActive || documentHandle !== handle) return@launch
            val refreshedMeta = withContext(Dispatchers.IO) {
                runCatching {
                    parseDocumentMeta(handle.metaJson(loaded.displayName, loaded.modifiedAt))
                }.getOrNull()
            }
            if (documentHandle !== handle) return@launch
            if (refreshedMeta != null) meta = refreshedMeta
            document = RenderDocument(
                id = loaded.document.id,
                blocks = LazyBlockList(handle),
                outline = LazyOutlineList(handle),
            )
            val entry = pendingRestoreEntry
            if (entry != null) {
                val sameHash = meta?.contentHash == entry.fileHash
                val anchor = if (sameHash) entry.anchor else null
                lastSavedPercent = entry.progressPercent
                lastSavedAnchor = anchor
                pendingRestoreEntry = null
                restoreDeferred = false
                restoreTarget = RestoreTarget(anchor, entry.progressPercent)
            }
        }
    }

    fun closeReader() {
        readerSheet = ReaderSheet.None
        screen = Screen.Library
    }

    fun openSettings() {
        screen = Screen.Settings
    }

    fun closeSettings() {
        screen = if (document != null) Screen.Reader else Screen.Library
    }

    fun openTransfer() {
        screen = Screen.Transfer
        if (!transferRunning) startTransfer()
    }

    fun navigate(screen: Screen) {
        this.screen = screen
    }

    fun anchorAt(blockIndex: Int): String? {
        return sectionAt(blockIndex)?.anchor
    }

    fun titleAt(blockIndex: Int): String {
        return sectionAt(blockIndex)?.title?.takeIf { it.isNotBlank() } ?: meta?.title ?: ""
    }

    fun blockIndexForAnchor(anchor: String): Int? {
        val handle = documentHandle ?: return null
        val json = runCatching { handle.blockForAnchorJson(anchor) }.getOrNull() ?: return null
        return json.trim().toIntOrNull()
    }

    private fun sectionAt(blockIndex: Int): OutlineItem? {
        val handle = documentHandle ?: return null
        val total = handle.blockCount().toInt()
        if (total <= 0) return null
        val safe = blockIndex.coerceIn(0, total - 1)
        return runCatching {
            parseOutlineItem(handle.sectionForBlockJson(safe.toUInt()))
        }.getOrNull()
    }

    fun percentFor(documentId: String): Double =
        progressList.firstOrNull { it.documentId == documentId }?.progressPercent ?: 0.0

    fun progressForCurrent(): Double = meta?.let { percentFor(it.id) } ?: 0.0

    fun recordProgress(firstVisibleIndex: Int, percent: Double) {
        val currentMeta = meta ?: return
        // 流式打开时后台索引尚未生成文件 hash；此时写入会清掉已有进度校验信息。
        if (currentMeta.contentHash.isEmpty()) return
        if (restoreDeferred || restoreTarget != null) return
        val safePercent = percent.coerceIn(0.0, 100.0)
        val anchor = anchorAt(firstVisibleIndex)
        if (kotlin.math.abs(safePercent - lastSavedPercent) < 0.5 && anchor == lastSavedAnchor) return
        lastSavedPercent = safePercent
        lastSavedAnchor = anchor
        val progress = ReadingProgress(
            documentId = currentMeta.id,
            anchor = anchor,
            scrollTop = 0.0,
            progressPercent = safePercent,
            fileHash = currentMeta.contentHash,
            updatedAt = System.currentTimeMillis(),
        )
        runCatching {
            val saved = parseReadingProgressOne(storageUpsertReadingProgressJson(root, progress.toJson()))
            progressList = progressList.filterNot { it.documentId == saved.documentId } + saved
        }
    }

    fun addBookmark(firstVisibleIndex: Int, percent: Double) {
        val currentMeta = meta ?: return
        val bookmark = Bookmark(
            id = "",
            documentId = currentMeta.id,
            anchor = anchorAt(firstVisibleIndex),
            progressPercent = percent.coerceIn(0.0, 100.0),
            title = titleAt(firstVisibleIndex),
            createdAt = System.currentTimeMillis(),
        )
        runCatching { storageAddBookmarkJson(root, bookmark.toJson()) }
            .onSuccess {
                reloadBookmarks()
                notify(tr("已添加书签"))
            }
            .onFailure { notify(tr("添加书签失败：%s", it.message ?: it.toString())) }
    }

    fun removeBookmark(bookmark: Bookmark) {
        runCatching { storageRemoveBookmark(root, bookmark.id) }
            .onSuccess { reloadBookmarks() }
            .onFailure { notify(tr("删除书签失败：%s", it.message ?: it.toString())) }
    }

    fun bookmarksForCurrentDocument(): List<Bookmark> {
        val docId = meta?.id ?: return emptyList()
        return bookmarks.filter { it.documentId == docId }
            .sortedWith(compareBy<Bookmark> { it.progressPercent }.thenBy { it.createdAt })
    }

    fun togglePin(entry: RecentFile) {
        runCatching { storageToggleRecentPin(root, entry.documentId) }
            .onSuccess { reloadRecent() }
            .onFailure { notify(tr("更新置顶失败：%s", it.message ?: it.toString())) }
    }

    fun removeRecent(entry: RecentFile) {
        runCatching { storageRemoveRecent(root, entry.documentId) }
            .onSuccess { reloadRecent() }
            .onFailure { notify(tr("移除最近文件失败：%s", it.message ?: it.toString())) }
    }

    fun search(query: String) {
        searchQuery = query
        cancelSearch()
        val handle = documentHandle
        if (query.isEmpty() || handle == null) {
            searchMatches = emptyList()
            return
        }
        val generation = searchGeneration
        searchMatches = emptyList()
        searchJob = scope.launch {
            val search = withContext(Dispatchers.IO) {
                runCatching { documentSearchStart(handle, query, false) }
            }
            search.getOrNull()?.let { session ->
                try {
                    val matches = mutableListOf<SearchMatch>()
                    while (isActive) {
                        val json = withContext(Dispatchers.IO) {
                            session.nextBatchJson(256u, 50u)
                        }
                        if (generation != searchGeneration) break
                        if (json != "[]") {
                            val batch = parseSearchMatches(json)
                            if (batch.isNotEmpty()) {
                                matches.addAll(batch)
                                searchMatches = matches.toList()
                            }
                        }
                        if (withContext(Dispatchers.IO) { session.isDone() }) {
                            while (isActive) {
                                val rest = withContext(Dispatchers.IO) { session.nextBatchJson(1024u, 0u) }
                                if (rest == "[]") break
                                val batch = parseSearchMatches(rest)
                                if (batch.isEmpty()) break
                                matches.addAll(batch)
                                searchMatches = matches.toList()
                            }
                            break
                        }
                    }
                } catch (c: CancellationException) {
                    throw c
                } catch (t: Throwable) {
                    if (generation == searchGeneration) {
                        searchMatches = emptyList()
                        notify(tr("搜索失败：%s", t.message ?: t.toString()))
                    }
                } finally {
                    withContext(NonCancellable + Dispatchers.IO) {
                        runCatching { session.cancel() }
                        session.destroy()
                    }
                }
            }
        }
    }

    fun clearSearch() {
        cancelSearch()
        searchQuery = ""
        searchMatches = emptyList()
    }

    private fun cancelSearch() {
        searchGeneration += 1
        searchJob?.cancel()
        searchJob = null
    }

    fun updatePrefs(transform: (Preferences) -> Preferences) {
        val updated = transform(prefs)
        if (updated == prefs) return
        UiLanguage.code = updated.language
        prefs = updated
        runCatching { storageSavePreferencesJson(root, updated.toJson()) }
            .onFailure { notify(tr("保存设置失败：%s", it.message ?: it.toString())) }
    }

    fun maybeAutoCheckForUpdates() {
        if (!prefs.autoCheckUpdates) return
        val last = updatePrefs.getLong("last_check", 0L)
        if (last > 0L && System.currentTimeMillis() - last < 24L * 60L * 60L * 1000L) return
        checkForUpdates(manual = false)
    }

    fun checkForUpdates(manual: Boolean) {
        if (updateChecking || updateDownloading) return
        updateChecking = true
        scope.launch {
            try {
                val info = withContext(Dispatchers.IO) {
                    val connection = URL("https://api.github.com/repos/Gouxinlijian/LiteMD/releases/latest")
                        .openConnection() as HttpURLConnection
                    connection.connectTimeout = 15_000
                    connection.readTimeout = 15_000
                    connection.requestMethod = "GET"
                    connection.setRequestProperty("User-Agent", "LiteMD/0.1.0")
                    connection.setRequestProperty("Accept", "application/vnd.github+json")
                    try {
                        if (connection.responseCode !in 200..299) {
                            throw IllegalStateException(tr("GitHub Releases 返回 %d", connection.responseCode))
                        }
                        val releaseJson = connection.inputStream
                            .bufferedReader(Charsets.UTF_8)
                            .use { it.readText() }
                        parseUpdateInfo(updateInfoJson(releaseJson, coreVersion(), "android"))
                    } finally {
                        connection.disconnect()
                    }
                }
                availableUpdate = info
                updatePrefs.edit().putLong("last_check", System.currentTimeMillis()).apply()
                if (!info.hasUpdate) {
                    if (manual) notify(tr("当前已是最新版本 LiteMD %s", info.currentVersion))
                } else {
                    showUpdateDialog = true
                }
            } catch (c: CancellationException) {
                throw c
            } catch (t: Throwable) {
                if (manual) notify(tr("检查更新失败：%s", t.message ?: t))
            } finally {
                updateChecking = false
            }
        }
    }

    fun dismissUpdateDialog() {
        if (updateDownloading) return
        showUpdateDialog = false
    }

    fun openReleasePage() {
        val url = availableUpdate?.releaseUrl?.takeIf { it.isNotBlank() } ?: return
        runCatching {
            appContext.startActivity(
                Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            )
        }.onFailure { notify(tr("无法打开发布页：%s", it.message ?: it.toString())) }
    }

    fun downloadAndInstallUpdate() {
        val info = availableUpdate ?: return
        val urlString = info.downloadUrl?.takeIf { it.isNotBlank() } ?: run {
            openReleasePage()
            return
        }
        if (updateDownloading) return
        updateDownloading = true
        updateDownloadProgress = null
        scope.launch {
            var handle: DownloadHandle? = null
            try {
                val target = withContext(Dispatchers.IO) {
                    val base = appContext.getExternalFilesDir(null) ?: appContext.filesDir
                    val dir = File(base, "updates").apply { mkdirs() }
                    val rawName = info.assetName?.takeIf { it.isNotBlank() }
                        ?: "LiteMD-${info.latestVersion}.apk"
                    val name = rawName.map { ch ->
                        if (ch.code < 32 || ch in "\\/:*?\"<>|") '_' else ch
                    }.joinToString("").trim().ifBlank { "LiteMD-${info.latestVersion}.apk" }
                    File(dir, name)
                }
                val download = withContext(Dispatchers.IO) {
                    updateDownloadStart(
                        urlString,
                        target.path,
                        info.assetSha256,
                        info.assetSize,
                        true,
                    )
                }
                handle = download
                while (!download.isDone()) {
                    delay(100)
                    val status = parseUpdateDownloadStatus(download.statusJson())
                    if (status.state == "failed" || status.state == "cancelled") {
                        throw IllegalStateException(status.error ?: tr("下载安装包失败。"))
                    }
                    if (status.state == "verifying") {
                        updateDownloadProgress = 1.0
                    } else {
                        status.progress?.let { updateDownloadProgress = it }
                    }
                }
                val status = parseUpdateDownloadStatus(download.statusJson())
                if (status.state != "completed") {
                    throw IllegalStateException(status.error ?: tr("下载安装包失败。"))
                }
                val file = File(status.destination.ifBlank { target.path })
                updateDownloadProgress = 1.0
                showUpdateDialog = false
                notify(tr("更新已下载，正在打开安装程序"))
                installApk(file)
            } catch (c: CancellationException) {
                throw c
            } catch (t: Throwable) {
                notify(tr("下载更新失败：%s", t.message ?: t))
            } finally {
                val current = handle
                if (current != null) {
                    withContext(NonCancellable + Dispatchers.IO) { current.destroy() }
                }
                updateDownloading = false
                updateDownloadProgress = null
            }
        }
    }

    private fun installApk(file: File) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            !appContext.packageManager.canRequestPackageInstalls()
        ) {
            notify(tr("请允许 LiteMD 安装未知应用后，再点击下载安装"))
            runCatching {
                appContext.startActivity(
                    Intent(
                        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:${appContext.packageName}"),
                    ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                )
            }
            return
        }
        val uri = FileProvider.getUriForFile(appContext, "${appContext.packageName}.fileprovider", file)
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        appContext.startActivity(intent)
    }

    fun startTransfer() {
        if (transferRunning) return
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val service = TransferService()
                    val url = service.start(transferInbox, 8737u.toUShort())
                    Triple(service, url, service.receivedJson())
                }
            }
            result.onSuccess { (service, url, received) ->
                transferService = service
                transferUrl = url
                transferReceived = parseReceivedFiles(received)
                transferRunning = true
                startTransferPolling()
            }.onFailure { notify(tr("启动传书服务失败：%s", it.message ?: it.toString())) }
        }
    }

    fun stopTransfer() {
        transferPollJob?.cancel()
        transferPollJob = null
        val service = transferService
        transferService = null
        transferRunning = false
        transferUrl = null
        if (service != null) {
            scope.launch { withContext(Dispatchers.IO) { runCatching { service.stop() } } }
        }
    }

    fun refreshTransfer() {
        val service = transferService ?: return
        scope.launch {
            val received = withContext(Dispatchers.IO) {
                runCatching { parseReceivedFiles(service.receivedJson()) }.getOrNull()
            } ?: return@launch
            handleReceived(received)
        }
    }

    private fun startTransferPolling() {
        transferPollJob?.cancel()
        transferPollJob = scope.launch {
            while (isActive && transferRunning) {
                delay(800)
                val service = transferService ?: break
                val received = withContext(Dispatchers.IO) {
                    runCatching { parseReceivedFiles(service.receivedJson()) }.getOrNull()
                } ?: continue
                handleReceived(received)
            }
        }
    }

    private fun handleReceived(received: List<ReceivedFile>) {
        val newFiles = received.filter { file -> transferReceived.none { it.path == file.path } }
        transferReceived = received
        val latest = newFiles.lastOrNull() ?: return
        notify(tr("已接收：%s", latest.name))
        if (latest.path.isNotBlank()) {
            openPath(File(latest.path))
        }
    }

    fun dispose() {
        stopTransfer()
        openJob?.cancel()
        scope.cancel()
    }
}
