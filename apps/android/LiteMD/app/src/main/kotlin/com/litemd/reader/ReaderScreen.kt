package com.litemd.reader

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.provider.DocumentsContract
import android.util.LruCache
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.List
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.UriHandler
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import kotlin.math.roundToInt

private object ReaderImageCache {
    private val cache = object : LruCache<String, ImageBitmap>(24 * 1024 * 1024) {
        override fun sizeOf(key: String, value: ImageBitmap): Int =
            value.asAndroidBitmap().allocationByteCount
    }

    fun get(key: String): ImageBitmap? = cache.get(key)
    fun put(key: String, value: ImageBitmap) {
        cache.put(key, value)
    }
}

@Composable
fun ReaderScreen(controller: LiteMdController) {
    val colors = LocalLiteColors.current
    val doc = controller.document
    val meta = controller.meta
    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()
    var currentPercent by remember(doc?.id) { mutableStateOf(controller.progressForCurrent()) }
    var firstIndex by remember(doc?.id) { mutableStateOf(0) }
    var currentAnchor by remember(doc?.id) { mutableStateOf<String?>(null) }
    var ready by remember(doc?.id) { mutableStateOf(false) }
    val latestIndex by rememberUpdatedState(firstIndex)
    val latestPercent by rememberUpdatedState(currentPercent)

    BackHandler {
        if (controller.readerSheet != ReaderSheet.None) {
            controller.readerSheet = ReaderSheet.None
        } else {
            controller.closeReader()
        }
    }

    LaunchedEffect(doc?.id) {
        ready = false
        val total = doc?.blocks?.size ?: 0
        val target = controller.takeRestoreTarget()
        if (total > 0) {
            val targetIndex = target?.anchor?.let { controller.blockIndexForAnchor(it) }
                ?: (((target?.percent ?: 0.0) / 100.0) * (total - 1)).roundToInt().coerceIn(0, total - 1)
            delay(50)
            listState.scrollToItem(targetIndex)
            firstIndex = targetIndex
            currentAnchor = controller.anchorAt(targetIndex)
            currentPercent = computeReaderPercent(listState, total)
        }
        ready = true
    }

    // 流式文档在后台索引完成后才拿到完整块数，此时再按保存的百分比/锚点恢复位置。
    LaunchedEffect(controller.restoreTarget, ready) {
        if (!ready) return@LaunchedEffect
        val target = controller.takeRestoreTarget() ?: return@LaunchedEffect
        val total = doc?.blocks?.size ?: 0
        if (total <= 0) return@LaunchedEffect
        val targetIndex = target.anchor?.let { controller.blockIndexForAnchor(it) }
            ?: ((target.percent / 100.0) * (total - 1)).roundToInt().coerceIn(0, total - 1)
        listState.scrollToItem(targetIndex)
        firstIndex = targetIndex
        currentAnchor = controller.anchorAt(targetIndex)
        currentPercent = computeReaderPercent(listState, total)
    }

    LaunchedEffect(doc?.id, ready) {
        if (!ready) return@LaunchedEffect
        val total = doc?.blocks?.size ?: 0
        var lastUiUpdate = 0L
        snapshotFlow { listState.firstVisibleItemIndex to listState.firstVisibleItemScrollOffset }
            .collectLatest { (index, _) ->
                val now = System.nanoTime()
                if (index != firstIndex || now - lastUiUpdate >= 80_000_000L) {
                    lastUiUpdate = now
                    firstIndex = index
                    currentPercent = computeReaderPercent(listState, total)
                    val anchor = controller.anchorAt(index)
                    if (anchor != currentAnchor) currentAnchor = anchor
                }
                delay(350)
                val percent = computeReaderPercent(listState, total)
                firstIndex = index
                currentPercent = percent
                currentAnchor = controller.anchorAt(index)
                controller.recordProgress(index, percent)
            }
    }

    DisposableEffect(doc?.id) {
        onDispose { controller.recordProgress(latestIndex, latestPercent) }
    }

    fun indexForJump(anchor: String?, percent: Double): Int {
        val total = doc?.blocks?.size ?: 0
        if (total == 0) return 0
        return anchor?.let { controller.blockIndexForAnchor(it) }
            ?: ((percent / 100.0) * (total - 1)).roundToInt().coerceIn(0, total - 1)
    }

    fun jumpTo(index: Int) {
        val total = doc?.blocks?.size ?: 0
        if (total == 0) return
        scope.launch { listState.animateScrollToItem(index.coerceIn(0, total - 1)) }
    }

    val baseUriHandler = LocalUriHandler.current
    val linkUriHandler = remember(baseUriHandler, controller) {
        object : UriHandler {
            override fun openUri(uri: String) {
                val internalAnchor = when {
                    uri.startsWith("litemd-anchor:") -> Uri.decode(uri.removePrefix("litemd-anchor:"))
                    uri.startsWith("#") -> Uri.decode(uri.drop(1))
                    else -> null
                }
                if (internalAnchor != null) {
                    val index = controller.blockIndexForAnchor(internalAnchor)
                    if (index != null) {
                        scope.launch {
                            val last = (controller.document?.blocks?.size ?: 1).coerceAtLeast(1) - 1
                            listState.animateScrollToItem(index.coerceIn(0, last))
                        }
                    }
                } else {
                    runCatching { baseUriHandler.openUri(uri) }
                }
            }
        }
    }

    Box(modifier = Modifier.fillMaxSize().background(colors.readingPaper)) {
        Column(modifier = Modifier.fillMaxSize()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(48.dp)
                    .padding(horizontal = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(onClick = { controller.closeReader() }, modifier = Modifier.size(44.dp)) {
                    Icon(Icons.Default.ArrowBack, contentDescription = tr("返回书库"), tint = colors.readingInk)
                }
                Column(
                    modifier = Modifier.weight(1f).padding(horizontal = 2.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(
                        text = meta?.title?.ifBlank { tr("未命名文档") } ?: tr("未命名文档"),
                        color = colors.readingInk,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = tr("已读 %d%%", currentPercent.roundToInt()),
                        color = colors.muted,
                        fontSize = 11.sp,
                        maxLines = 1,
                    )
                }
                IconButton(
                    onClick = { controller.addBookmark(firstIndex, currentPercent) },
                    modifier = Modifier.size(44.dp),
                ) {
                    Text("☆", color = colors.readingInk, fontSize = 22.sp)
                }
            }
            Box(modifier = Modifier.fillMaxWidth().height(2.dp)) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth((currentPercent / 100.0).toFloat().coerceIn(0f, 1f))
                        .height(2.dp)
                        .background(colors.primary),
                )
            }

            if (doc == null) {
                Column(
                    modifier = Modifier.fillMaxSize(),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    Text(tr("还没有打开的文档"), color = colors.readingInk, fontSize = 16.sp)
                    Spacer(Modifier.height(8.dp))
                    Text(tr("返回书库选择一份 Markdown 文件。"), color = colors.muted, fontSize = 12.sp)
                }
            } else {
                CompositionLocalProvider(LocalUriHandler provides linkUriHandler) {
                    LazyColumn(
                        state = listState,
                        modifier = Modifier.weight(1f).fillMaxWidth(),
                        contentPadding = PaddingValues(start = 22.dp, end = 22.dp, top = 14.dp, bottom = 28.dp),
                    ) {
                        if (doc.blocks.isEmpty()) {
                            item {
                                Text(
                                    text = tr("这份文档没有可显示的内容。"),
                                    color = colors.muted,
                                    fontSize = 14.sp,
                                    modifier = Modifier.padding(vertical = 24.dp),
                                )
                            }
                        }
                        items(doc.blocks.size) { index ->
                            BlockView(
                                block = doc.blocks[index],
                                baseSize = controller.prefs.fontSize.toFloat(),
                                fontFamily = resolveReaderFont(controller.prefs.fontFamily),
                                lineHeightMul = controller.prefs.lineHeight.toFloat(),
                                imageBasePath = controller.currentDocumentPath,
                            )
                        }
                    }
                }
            }

            ReaderBottomBar(
                activeSheet = controller.readerSheet,
                onOutline = { controller.readerSheet = ReaderSheet.Outline },
                onSearch = { controller.readerSheet = ReaderSheet.Search },
                onBookmarks = { controller.readerSheet = ReaderSheet.Bookmarks },
                onSettings = { controller.openSettings() },
            )
        }

        if (controller.readerSheet != ReaderSheet.None) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(Color.Black.copy(alpha = 0.48f))
                    .clickable { controller.readerSheet = ReaderSheet.None },
            )
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .fillMaxHeight(0.72f)
                    .align(Alignment.BottomCenter)
                    .clip(RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp))
                    .background(colors.surface),
            ) {
                Box(
                    modifier = Modifier
                        .padding(top = 10.dp)
                        .size(width = 36.dp, height = 4.dp)
                        .align(Alignment.CenterHorizontally)
                        .clip(RoundedCornerShape(50))
                        .background(colors.line),
                )
                when (controller.readerSheet) {
                    ReaderSheet.Outline -> OutlineSheet(
                        controller = controller,
                        currentAnchor = currentAnchor,
                        onClose = { controller.readerSheet = ReaderSheet.None },
                        onJump = { item ->
                            controller.readerSheet = ReaderSheet.None
                            jumpTo(controller.blockIndexForAnchor(item.anchor) ?: 0)
                        },
                    )
                    ReaderSheet.Search -> SearchSheet(
                        controller = controller,
                        onClose = { controller.readerSheet = ReaderSheet.None },
                        onJump = { match ->
                            controller.readerSheet = ReaderSheet.None
                            jumpTo(match.blockIndex)
                        },
                    )
                    ReaderSheet.Bookmarks -> BookmarksSheet(
                        controller = controller,
                        onClose = { controller.readerSheet = ReaderSheet.None },
                        onJump = { bookmark ->
                            controller.readerSheet = ReaderSheet.None
                            jumpTo(indexForJump(bookmark.anchor, bookmark.progressPercent))
                        },
                    )
                    ReaderSheet.None -> Unit
                }
            }
        }
    }
}

private fun computeReaderPercent(listState: LazyListState, total: Int): Double {
    if (total <= 0) return 0.0
    val info = listState.layoutInfo
    val visible = info.visibleItemsInfo
    if (visible.isEmpty()) return 0.0
    val first = visible.first()
    val last = visible.last()
    if (last.index >= total - 1) return 100.0
    val span = (last.offset + last.size - first.offset).coerceAtLeast(1)
    val fraction = ((info.viewportEndOffset - first.offset).toFloat() / span.toFloat()).coerceIn(0f, 1f)
    return ((first.index + fraction) / total * 100.0).coerceIn(0.0, 100.0)
}

private fun resolveReaderFont(key: String): FontFamily = when (key) {
    "sans", "yahei" -> FontFamily.SansSerif
    "mono" -> FontFamily.Monospace
    else -> FontFamily.Serif
}

@Composable
private fun ReaderBottomBar(
    activeSheet: ReaderSheet,
    onOutline: () -> Unit,
    onSearch: () -> Unit,
    onBookmarks: () -> Unit,
    onSettings: () -> Unit,
) {
    val colors = LocalLiteColors.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(62.dp)
            .background(colors.surface)
            .border(1.dp, colors.line.copy(alpha = 0.35f)),
    ) {
        BottomBarItem(
            label = tr("目录"),
            active = activeSheet == ReaderSheet.Outline,
            onClick = onOutline,
            modifier = Modifier.weight(1f),
        ) {
            Icon(
                Icons.Default.List,
                contentDescription = null,
                tint = if (activeSheet == ReaderSheet.Outline) colors.primary else colors.muted,
                modifier = Modifier.size(22.dp),
            )
        }
        BottomBarItem(
            label = tr("搜索"),
            active = activeSheet == ReaderSheet.Search,
            onClick = onSearch,
            modifier = Modifier.weight(1f),
        ) {
            Icon(
                Icons.Default.Search,
                contentDescription = null,
                tint = if (activeSheet == ReaderSheet.Search) colors.primary else colors.muted,
                modifier = Modifier.size(22.dp),
            )
        }
        BottomBarItem(
            label = tr("书签"),
            active = activeSheet == ReaderSheet.Bookmarks,
            onClick = onBookmarks,
            modifier = Modifier.weight(1f),
        ) {
            Text(
                text = if (activeSheet == ReaderSheet.Bookmarks) "★" else "☆",
                color = if (activeSheet == ReaderSheet.Bookmarks) colors.primary else colors.muted,
                fontSize = 21.sp,
            )
        }
        BottomBarItem(
            label = tr("设置"),
            active = false,
            onClick = onSettings,
            modifier = Modifier.weight(1f),
        ) {
            Icon(
                Icons.Default.Settings,
                contentDescription = null,
                tint = colors.muted,
                modifier = Modifier.size(22.dp),
            )
        }
    }
}

@Composable
private fun BottomBarItem(
    label: String,
    active: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: @Composable () -> Unit,
) {
    val colors = LocalLiteColors.current
    Column(
        modifier = modifier
            .fillMaxHeight()
            .clickable { onClick() },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        icon()
        Spacer(Modifier.height(3.dp))
        Text(
            text = label,
            color = if (active) colors.primary else colors.muted,
            fontSize = 11.sp,
            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
        )
    }
}

@Composable
private fun SheetHeader(title: String, subtitle: String, onClose: () -> Unit) {
    val colors = LocalLiteColors.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = 22.dp, end = 10.dp, top = 4.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = title,
            color = colors.text,
            fontFamily = LiteType.serif,
            fontSize = 22.sp,
            fontWeight = FontWeight.SemiBold,
        )
        Spacer(Modifier.width(10.dp))
        Text(text = subtitle, color = colors.muted, fontSize = 11.sp, modifier = Modifier.weight(1f))
        IconButton(onClick = onClose, modifier = Modifier.size(44.dp)) {
            Icon(Icons.Default.Close, contentDescription = tr("关闭"), tint = colors.muted)
        }
    }
}

@Composable
private fun ColumnScope.OutlineSheet(
    controller: LiteMdController,
    currentAnchor: String?,
    onClose: () -> Unit,
    onJump: (OutlineItem) -> Unit,
) {
    val colors = LocalLiteColors.current
    val outline = controller.document?.outline ?: emptyList()
    SheetHeader(title = tr("目录"), subtitle = tr("%d 个章节", outline.size), onClose = onClose)
    if (outline.isEmpty()) {
        Text(
            text = tr("这份文档没有标题。"),
            color = colors.muted,
            fontSize = 13.sp,
            modifier = Modifier.padding(horizontal = 22.dp, vertical = 16.dp),
        )
    } else {
        LazyColumn(
            modifier = Modifier.fillMaxWidth().weight(1f),
            contentPadding = PaddingValues(start = 10.dp, end = 10.dp, bottom = 12.dp),
        ) {
            items(outline.size) { index ->
                val item = outline[index]
                val active = item.anchor == currentAnchor
                val sub = item.level >= 3
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(vertical = 2.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(if (active) colors.primary.copy(alpha = 0.13f) else Color.Transparent)
                        .clickable { onJump(item) }
                        .padding(start = if (sub) 38.dp else 14.dp, end = 14.dp, top = 14.dp, bottom = 14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (!sub) {
                        val number = (outline as? LazyOutlineList)?.chapterNumber(index)
                            ?: outline.take(index + 1).count { it.level == 2 }
                        Text(
                            text = number.toString().padStart(2, '0'),
                            color = if (active) colors.primaryStrong else colors.muted,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.width(24.dp),
                        )
                    }
                    Text(
                        text = item.title,
                        color = if (active) colors.primaryStrong else if (sub) colors.muted else colors.text,
                        fontSize = 14.sp,
                        fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                        lineHeight = 20.sp,
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
    }
}

@Composable
private fun ColumnScope.SearchSheet(
    controller: LiteMdController,
    onClose: () -> Unit,
    onJump: (SearchMatch) -> Unit,
) {
    val colors = LocalLiteColors.current
    val doc = controller.document
    val query = controller.searchQuery
    val matches = controller.searchMatches
    SheetHeader(title = tr("搜索"), subtitle = if (query.isBlank()) tr("在文档中搜索") else tr("%d 处「%s」", matches.size, query), onClose = onClose)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 22.dp, vertical = 4.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(colors.surface)
            .border(1.dp, colors.primary, RoundedCornerShape(12.dp))
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Default.Search, contentDescription = null, tint = colors.muted, modifier = Modifier.size(18.dp))
        Spacer(Modifier.width(7.dp))
        Box(modifier = Modifier.weight(1f).height(46.dp), contentAlignment = Alignment.CenterStart) {
            if (query.isEmpty()) {
                Text(tr("搜索文档内容"), color = colors.muted, fontSize = 15.sp)
            }
            BasicTextField(
                value = query,
                onValueChange = { controller.search(it) },
                singleLine = true,
                textStyle = TextStyle(color = colors.text, fontSize = 15.sp),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (query.isNotEmpty()) {
            IconButton(onClick = { controller.clearSearch() }, modifier = Modifier.size(44.dp)) {
                Icon(Icons.Default.Close, contentDescription = tr("清空搜索"), tint = colors.muted, modifier = Modifier.size(16.dp))
            }
        }
    }
    Spacer(Modifier.height(8.dp))
    if (doc == null) return
    if (matches.isEmpty()) {
        Text(
            text = if (query.isBlank()) tr("输入关键字开始查找。") else tr("没有找到匹配的内容。"),
            color = colors.muted,
            fontSize = 13.sp,
            modifier = Modifier.padding(horizontal = 22.dp, vertical = 10.dp),
        )
        return
    }
    LazyColumn(
        modifier = Modifier.fillMaxWidth().weight(1f),
        contentPadding = PaddingValues(start = 22.dp, end = 22.dp, bottom = 16.dp),
    ) {
        items(matches.size) { index ->
            val match = matches[index]
            val blockText = blockPlainText(doc.blocks.getOrNull(match.blockIndex) ?: ParagraphBlock(emptyList()))
            val snippet = readerSnippet(blockText, match.start.toInt(), match.end.toInt())
            val heading = controller.titleAt(match.blockIndex)
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable { onJump(match) }
                    .padding(vertical = 13.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = "${match.blockIndex + 1} · $heading",
                        color = colors.muted,
                        fontSize = 11.sp,
                    )
                    Text(text = tr("第 %d 块", match.blockIndex + 1), color = colors.muted, fontSize = 11.sp)
                }
                Spacer(Modifier.height(3.dp))
                Text(
                    text = snippet,
                    color = colors.text,
                    fontFamily = LiteType.serif,
                    fontSize = 14.sp,
                    lineHeight = 24.sp,
                )
                if (index != matches.lastIndex) {
                    Box(Modifier.fillMaxWidth().height(1.dp).background(colors.line.copy(alpha = 0.35f)))
                }
            }
        }
    }
}

private fun readerSnippet(text: String, start: Int, end: Int): String {
    val from = (start - 18).coerceAtLeast(0)
    val to = (end + 36).coerceAtMost(text.length)
    val prefix = if (from > 0) "…" else ""
    val suffix = if (to < text.length) "…" else ""
    return prefix + text.substring(from, to).replace('\n', ' ') + suffix
}

@Composable
private fun ColumnScope.BookmarksSheet(
    controller: LiteMdController,
    onClose: () -> Unit,
    onJump: (Bookmark) -> Unit,
) {
    val colors = LocalLiteColors.current
    val items = controller.bookmarksForCurrentDocument()
    SheetHeader(title = tr("书签"), subtitle = tr("%d 个书签", items.size), onClose = onClose)
    if (items.isEmpty()) {
        Text(
            text = tr("还没有书签。阅读时点右上角的星标即可添加。"),
            color = colors.muted,
            fontSize = 13.sp,
            modifier = Modifier.padding(horizontal = 22.dp, vertical = 16.dp),
        )
        return
    }
    LazyColumn(
        modifier = Modifier.fillMaxWidth().weight(1f),
        contentPadding = PaddingValues(start = 10.dp, end = 10.dp, bottom = 16.dp),
    ) {
        items(items.size) { index ->
            val item = items[index]
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable { onJump(item) }
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = item.title.ifBlank { tr("书签") },
                        color = colors.text,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(text = tr("已读 %d%%", item.progressPercent.roundToInt()), color = colors.muted, fontSize = 11.sp)
                }
                IconButton(
                    onClick = { controller.removeBookmark(item) },
                    modifier = Modifier.size(44.dp),
                ) {
                    Text(tr("删除"), color = colors.muted, fontSize = 12.sp)
                }
            }
            if (index != items.lastIndex) {
                Box(Modifier.fillMaxWidth().padding(horizontal = 12.dp).height(1.dp).background(colors.line.copy(alpha = 0.35f)))
            }
        }
    }
}

@Composable
private fun BlockView(
    block: Block,
    baseSize: Float,
    fontFamily: FontFamily,
    lineHeightMul: Float,
    imageBasePath: String? = null,
    modifier: Modifier = Modifier,
) {
    val colors = LocalLiteColors.current
    val bodyStyle = TextStyle(
        color = colors.readingInk,
        fontFamily = fontFamily,
        fontSize = baseSize.sp,
        lineHeight = (baseSize * lineHeightMul).sp,
        fontWeight = FontWeight.Normal,
    )
    when (block) {
        is HeadingBlock -> {
            val size = when (block.level) {
                1 -> baseSize * 1.9f
                2 -> baseSize * 1.35f
                3 -> baseSize * 0.95f
                else -> baseSize * 0.9f
            }
            val style = TextStyle(
                color = colors.readingInk,
                fontFamily = if (block.level <= 2) LiteType.serif else LiteType.sans,
                fontSize = size.sp,
                lineHeight = (size * if (block.level <= 2) 1.3f else 1.45f).sp,
                fontWeight = FontWeight.SemiBold,
            )
            val top = when (block.level) {
                1 -> 8
                2 -> 26
                3 -> 22
                else -> 18
            }
            val bottom = when (block.level) {
                1 -> 12
                2 -> 10
                3 -> 8
                else -> 6
            }
            InlineText(
                inlines = block.inlines,
                style = style,
                fontSize = size,
                modifier = modifier.fillMaxWidth().padding(top = top.dp, bottom = bottom.dp),
            )
        }
        is ParagraphBlock -> ParagraphBlockView(
            inlines = block.inlines,
            style = bodyStyle,
            fontSize = baseSize,
            modifier = modifier.fillMaxWidth().padding(bottom = 15.dp),
            imageBasePath = imageBasePath,
        )
        is CodeBlock -> {
            Box(
                modifier = modifier
                    .fillMaxWidth()
                    .padding(bottom = 12.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(Color(0xFF25211B))
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 15.dp, vertical = 14.dp),
            ) {
                Text(
                    text = block.code,
                    color = Color(0xFFEEE7D9),
                    fontFamily = LiteType.mono,
                    fontSize = (baseSize * 0.78f).sp,
                    lineHeight = (baseSize * 0.78f * 1.65f).sp,
                )
            }
        }
        is ListBlock -> Column(modifier = modifier.fillMaxWidth().padding(bottom = 10.dp)) {
            block.items.forEachIndexed { index, item ->
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.Top,
                ) {
                    val marker = when {
                        item.checked != null -> if (item.checked) "☑" else "☐"
                        block.ordered -> "${(block.start ?: 1L) + index}."
                        else -> "•"
                    }
                    Text(
                        text = marker,
                        color = colors.muted,
                        fontFamily = LiteType.sans,
                        fontSize = baseSize.sp,
                        lineHeight = (baseSize * lineHeightMul).sp,
                        modifier = Modifier.width(24.dp),
                    )
                    Column(modifier = Modifier.weight(1f)) {
                        item.blocks.forEach { child ->
                            BlockView(child, baseSize, fontFamily, lineHeightMul, imageBasePath)
                        }
                    }
                }
            }
        }
        is BlockQuote -> Row(
            modifier = modifier
                .fillMaxWidth()
                .padding(vertical = 8.dp)
                .clip(RoundedCornerShape(2.dp))
                .background(Color.Transparent),
        ) {
            Box(
                modifier = Modifier
                    .width(2.dp)
                    .heightIn(min = 32.dp)
                    .background(colors.primary),
            )
            Column(modifier = Modifier.weight(1f).padding(start = 15.dp)) {
                block.blocks.forEach { child ->
                    if (child is ParagraphBlock) {
                        ParagraphBlockView(
                            inlines = child.inlines,
                            style = bodyStyle.copy(
                                fontSize = (baseSize * 1.1f).sp,
                                lineHeight = (baseSize * 1.1f * 1.65f).sp,
                            ),
                            fontSize = baseSize * 1.1f,
                            imageBasePath = imageBasePath,
                        )
                    } else {
                        BlockView(child, baseSize, fontFamily, lineHeightMul, imageBasePath)
                    }
                }
            }
        }
        is TableBlock -> TableBlockView(block, baseSize, fontFamily)
        is HtmlBlock -> Text(
            text = block.html,
            color = colors.muted,
            fontFamily = LiteType.mono,
            fontSize = (baseSize * 0.8f).sp,
            lineHeight = (baseSize * 1.4f).sp,
            modifier = modifier.fillMaxWidth().padding(bottom = 12.dp),
        )
        RuleBlock -> Box(
            modifier = modifier
                .fillMaxWidth()
                .padding(vertical = 16.dp)
                .height(1.dp)
                .background(colors.readingRule),
        )
    }
}

private sealed interface ParagraphSegment {
    data class Text(val inlines: List<Inline>) : ParagraphSegment
    data class Picture(val url: String, val alt: String) : ParagraphSegment
}

private fun splitParagraphSegments(inlines: List<Inline>): List<ParagraphSegment> {
    val segments = mutableListOf<ParagraphSegment>()
    val buffer = mutableListOf<Inline>()
    for (inline in inlines) {
        if (inline is ImageInline) {
            if (buffer.isNotEmpty()) {
                segments.add(ParagraphSegment.Text(buffer.toList()))
                buffer.clear()
            }
            segments.add(ParagraphSegment.Picture(inline.url, inline.alt))
        } else {
            buffer.add(inline)
        }
    }
    if (buffer.isNotEmpty()) segments.add(ParagraphSegment.Text(buffer.toList()))
    return segments
}

@Composable
private fun ParagraphBlockView(
    inlines: List<Inline>,
    style: TextStyle,
    fontSize: Float,
    modifier: Modifier = Modifier,
    imageBasePath: String? = null,
) {
    val segments = remember(inlines) { splitParagraphSegments(inlines) }
    if (segments.none { it is ParagraphSegment.Picture }) {
        InlineText(inlines, style, fontSize, modifier)
        return
    }
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        segments.forEach { segment ->
            when (segment) {
                is ParagraphSegment.Text -> InlineText(segment.inlines, style, fontSize)
                is ParagraphSegment.Picture ->
                    MarkdownImageView(segment.url, segment.alt, imageBasePath, fontSize)
            }
        }
    }
}

@Composable
private fun MarkdownImageView(
    url: String,
    alt: String,
    imageBasePath: String?,
    fontSize: Float,
) {
    val colors = LocalLiteColors.current
    val context = LocalContext.current
    val maxSide = remember(context) { readerImageMaxSide(context) }
    val cacheKey = remember(url, imageBasePath, maxSide) {
        "$maxSide|${imageBasePath.orEmpty()}|$url"
    }
    var bitmap by remember(url, imageBasePath, maxSide) {
        mutableStateOf(ReaderImageCache.get(cacheKey))
    }
    var failed by remember(url, imageBasePath, maxSide) { mutableStateOf(false) }
    LaunchedEffect(url, imageBasePath, maxSide) {
        val cached = ReaderImageCache.get(cacheKey)
        if (cached != null) {
            bitmap = cached
            failed = false
            return@LaunchedEffect
        }
        bitmap = null
        failed = false
        val loaded = withContext(Dispatchers.IO) {
            loadImageBitmap(context, url, imageBasePath, maxSide)
        }
        if (loaded != null) ReaderImageCache.put(cacheKey, loaded)
        bitmap = loaded
        failed = loaded == null
    }
    Column(
        modifier = Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        val image = bitmap
        when {
            image != null -> Image(
                bitmap = image,
                contentDescription = alt.ifBlank { tr("图片") },
                contentScale = ContentScale.Fit,
                modifier = Modifier.fillMaxWidth().heightIn(max = 460.dp),
            )
            failed -> Text(
                text = if (alt.isBlank()) tr("[图片加载失败]") else tr("[图片：%s]", alt),
                color = colors.muted,
                fontSize = (fontSize * 0.78f).sp,
            )
            else -> Text(
                text = tr("图片加载中…"),
                color = colors.muted,
                fontSize = (fontSize * 0.78f).sp,
                modifier = Modifier.padding(vertical = 8.dp),
            )
        }
        if (image != null && alt.isNotBlank()) {
            Text(
                text = alt,
                color = colors.muted,
                fontSize = (fontSize * 0.78f).sp,
                lineHeight = (fontSize * 0.78f * 1.4f).sp,
            )
        }
    }
}

private fun readerImageMaxSide(context: Context): Int {
    val metrics = context.resources.displayMetrics
    val displayWidth = maxOf(metrics.widthPixels, (460f * metrics.density).toInt())
    return displayWidth.coerceIn(720, 1600)
}

private fun calculateInSampleSize(width: Int, height: Int, maxSide: Int): Int {
    if (width <= 0 || height <= 0) return 1
    var sample = 1
    while (maxOf(width, height) / sample > maxSide && sample < 32) {
        sample = sample shl 1
    }
    return sample
}

private fun decodeSampledBytes(bytes: ByteArray?, maxSide: Int): Bitmap? {
    if (bytes == null || bytes.isEmpty()) return null
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    val options = BitmapFactory.Options().apply {
        inSampleSize = calculateInSampleSize(bounds.outWidth, bounds.outHeight, maxSide)
    }
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
}

private fun decodeSampledFile(file: File, maxSide: Int): Bitmap? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file.absolutePath, bounds)
    val options = BitmapFactory.Options().apply {
        inSampleSize = calculateInSampleSize(bounds.outWidth, bounds.outHeight, maxSide)
    }
    return BitmapFactory.decodeFile(file.absolutePath, options)
}

private fun loadImageBitmap(
    context: Context,
    rawUrl: String,
    imageBasePath: String?,
    maxSide: Int,
): ImageBitmap? {
    val trimmed = rawUrl.trim()
    if (trimmed.isEmpty()) return null
    return try {
        val bitmap = when {
            trimmed.startsWith("http://", ignoreCase = true) ||
                trimmed.startsWith("https://", ignoreCase = true) -> {
                val connection = URL(trimmed).openConnection() as HttpURLConnection
                connection.connectTimeout = 10_000
                connection.readTimeout = 15_000
                connection.instanceFollowRedirects = true
                connection.setRequestProperty("User-Agent", "LiteMD/0.1")
                try {
                    decodeSampledBytes(connection.inputStream.use { it.readBytes() }, maxSide)
                } finally {
                    connection.disconnect()
                }
            }
            trimmed.startsWith("content://", ignoreCase = true) ->
                context.contentResolver.openInputStream(Uri.parse(trimmed))?.use {
                    decodeSampledBytes(it.readBytes(), maxSide)
                }
            else -> {
                val local = resolveLocalImageFile(trimmed, imageBasePath)?.takeIf { it.isFile }
                if (local != null) {
                    decodeSampledFile(local, maxSide)
                } else {
                    resolveTreeRelativeImage(trimmed, imageBasePath)?.let { uri ->
                        context.contentResolver.openInputStream(uri)?.use {
                            decodeSampledBytes(it.readBytes(), maxSide)
                        }
                    }
                }
            }
        }
        bitmap?.asImageBitmap()
    } catch (_: Exception) {
        null
    }
}

private fun resolveTreeRelativeImage(rawUrl: String, imageBasePath: String?): Uri? {
    if (imageBasePath == null || !imageBasePath.startsWith("content://")) return null
    val base = Uri.parse(imageBasePath)
    val documentId = runCatching { DocumentsContract.getDocumentId(base) }.getOrNull() ?: return null
    val treeId = runCatching { DocumentsContract.getTreeDocumentId(base) }.getOrNull() ?: return null
    val authority = base.authority ?: return null
    val parentId = documentId.substringBeforeLast('/', missingDelimiterValue = "")
    val relative = Uri.decode(rawUrl)
    val siblingId = if (parentId.isEmpty()) relative else "$parentId/$relative"
    val treeUri = DocumentsContract.buildTreeDocumentUri(authority, treeId)
    return runCatching {
        DocumentsContract.buildDocumentUriUsingTree(treeUri, siblingId)
    }.getOrNull()
}

private fun resolveLocalImageFile(rawUrl: String, imageBasePath: String?): File? {
    if (rawUrl.startsWith("file://", ignoreCase = true)) {
        return Uri.parse(rawUrl).path?.let(::File)
    }
    val decoded = Uri.decode(rawUrl)
    if (decoded.startsWith("/")) return File(decoded)
    if (imageBasePath.isNullOrBlank()) return null
    val baseFile = when {
        imageBasePath.startsWith("file://", ignoreCase = true) ->
            Uri.parse(imageBasePath).path?.let(::File)
        !imageBasePath.contains("://") -> File(imageBasePath)
        else -> null
    }
    return baseFile?.parentFile?.let { File(it, decoded) }
}

@Composable
private fun TableBlockView(block: TableBlock, baseSize: Float, fontFamily: FontFamily) {
    val colors = LocalLiteColors.current
    val columns = maxOf(block.header.size, block.rows.maxOfOrNull { it.size } ?: 0).coerceAtLeast(1)
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(bottom = 14.dp)
            .clip(RoundedCornerShape(8.dp))
            .border(1.dp, colors.line.copy(alpha = 0.55f), RoundedCornerShape(8.dp)),
    ) {
        fun cellAlign(index: Int): TextAlign = when (block.alignments.getOrNull(index)) {
            "center" -> TextAlign.Center
            "right" -> TextAlign.End
            else -> TextAlign.Start
        }
        Row(modifier = Modifier.fillMaxWidth().background(colors.surface2)) {
            for (col in 0 until columns) {
                val inlines = block.header.getOrNull(col) ?: emptyList()
                InlineText(
                    inlines = inlines,
                    style = TextStyle(
                        color = colors.text,
                        fontFamily = LiteType.sans,
                        fontSize = (baseSize * 0.82f).sp,
                        fontWeight = FontWeight.SemiBold,
                        textAlign = cellAlign(col),
                    ),
                    fontSize = baseSize * 0.82f,
                    modifier = Modifier.weight(1f).padding(horizontal = 8.dp, vertical = 8.dp),
                )
            }
        }
        block.rows.forEach { row ->
            Box(Modifier.fillMaxWidth().height(1.dp).background(colors.line.copy(alpha = 0.45f)))
            Row(modifier = Modifier.fillMaxWidth()) {
                for (col in 0 until columns) {
                    val inlines = row.getOrNull(col) ?: emptyList()
                    InlineText(
                        inlines = inlines,
                        style = TextStyle(
                            color = colors.readingInk,
                            fontFamily = fontFamily,
                            fontSize = (baseSize * 0.82f).sp,
                            lineHeight = (baseSize * 1.45f).sp,
                            textAlign = cellAlign(col),
                        ),
                        fontSize = baseSize * 0.82f,
                        modifier = Modifier.weight(1f).padding(horizontal = 8.dp, vertical = 8.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun InlineText(
    inlines: List<Inline>,
    style: TextStyle,
    fontSize: Float,
    modifier: Modifier = Modifier,
) {
    val colors = LocalLiteColors.current
    val annotated = remember(inlines, colors, fontSize) {
        buildInlineText(inlines, colors.primary, colors.surface2, fontSize)
    }
    Text(text = annotated, style = style, modifier = modifier)
}

private fun buildInlineText(
    inlines: List<Inline>,
    linkColor: Color,
    codeBackground: Color,
    baseSize: Float,
): AnnotatedString = buildAnnotatedString {
    fun appendAll(list: List<Inline>, span: SpanStyle) {
        for (inline in list) {
            when (inline) {
                is TextInline -> withStyle(span) { append(inline.text) }
                is StrongInline -> appendAll(inline.children, span.copy(fontWeight = FontWeight.Bold))
                is EmphasisInline -> appendAll(inline.children, span.copy(fontStyle = FontStyle.Italic))
                is StrikeInline -> appendAll(inline.children, span.copy(textDecoration = TextDecoration.LineThrough))
                is CodeInline -> withStyle(
                    span.copy(
                        fontFamily = LiteType.mono,
                        fontSize = (baseSize * 0.84f).sp,
                        background = codeBackground,
                    ),
                ) { append(inline.text) }
                is LinkInline -> {
                    val target = if (inline.url.startsWith("#")) {
                        "litemd-anchor:" + Uri.encode(inline.url.drop(1))
                    } else {
                        inline.url
                    }
                    withLink(
                        LinkAnnotation.Url(
                            target,
                            TextLinkStyles(
                                style = SpanStyle(
                                    color = linkColor,
                                    textDecoration = TextDecoration.Underline,
                                ),
                            ),
                        ),
                    ) {
                        appendAll(inline.children, span)
                    }
                }
                is ImageInline -> withStyle(span.copy(fontStyle = FontStyle.Italic)) {
                    append(if (inline.alt.isBlank()) tr("[图片]") else tr("[图片：%s]", inline.alt))
                }
                HardBreak -> append('\n')
                SoftBreak -> append(' ')
                is HtmlInline -> append(inline.html)
            }
        }
    }
    appendAll(inlines, SpanStyle())
}
