package com.litemd.reader

import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt

@Composable
fun LiteMdApp(controller: LiteMdController) {
    UiLanguage.code = controller.prefs.language
    LiteMdTheme(controller.prefs.theme) {
        androidx.compose.runtime.key(controller.prefs.language) {
        val colors = LocalLiteColors.current
        val context = LocalContext.current
        val notice = controller.notice
        LaunchedEffect(notice) {
            if (!notice.isNullOrEmpty()) {
                Toast.makeText(context, notice, Toast.LENGTH_SHORT).show()
                controller.notice = null
            }
        }
        Surface(modifier = Modifier.fillMaxSize(), color = colors.background) {
            Box(modifier = Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
                when (controller.screen) {
                    Screen.Library -> LibraryScreen(controller)
                    Screen.Reader -> ReaderScreen(controller)
                    Screen.Settings -> SettingsScreen(controller)
                    Screen.Transfer -> TransferScreen(controller)
                }
            }
        }
        val update = controller.availableUpdate
        if (update != null && update.hasUpdate && controller.showUpdateDialog) {
            AlertDialog(
                onDismissRequest = {
                    if (!controller.updateDownloading) controller.dismissUpdateDialog()
                },
                title = { Text(tr("发现新版本 LiteMD %s", update.latestVersion)) },
                text = {
                    val notes = update.releaseNotes.trim().ifEmpty { tr("此次发布没有附加说明。") }
                    Column {
                        Text(
                            text = tr("当前版本：%s", update.currentVersion),
                            color = colors.muted,
                            fontSize = 12.sp,
                        )
                        Spacer(Modifier.height(12.dp))
                        Text(
                            text = tr("更新内容"),
                            color = colors.muted,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Spacer(Modifier.height(6.dp))
                        Box(
                            Modifier
                                .fillMaxWidth()
                                .heightIn(max = 240.dp)
                                .verticalScroll(rememberScrollState())
                        ) {
                            Text(
                                text = notes,
                                color = colors.text,
                                fontSize = 13.sp,
                                lineHeight = 20.sp,
                            )
                        }
                        if (controller.updateDownloading) {
                            Spacer(Modifier.height(14.dp))
                            val progress = controller.updateDownloadProgress
                            if (progress != null) {
                                LinearProgressIndicator(
                                    progress = { progress.toFloat().coerceIn(0f, 1f) },
                                    modifier = Modifier.fillMaxWidth(),
                                    color = colors.primaryStrong,
                                    trackColor = colors.surface2,
                                )
                                Spacer(Modifier.height(6.dp))
                                Text(
                                    text = tr("正在下载更新… %d%%", (progress * 100).roundToInt()),
                                    color = colors.muted,
                                    fontSize = 12.sp,
                                )
                            } else {
                                LinearProgressIndicator(
                                    modifier = Modifier.fillMaxWidth(),
                                    color = colors.primaryStrong,
                                    trackColor = colors.surface2,
                                )
                                Spacer(Modifier.height(6.dp))
                                Text(
                                    text = tr("正在下载更新…"),
                                    color = colors.muted,
                                    fontSize = 12.sp,
                                )
                            }
                        }
                    }
                },
                confirmButton = {
                    if (update.downloadUrl == null) {
                        TextButton(onClick = {
                            controller.openReleasePage()
                            controller.dismissUpdateDialog()
                        }) {
                            Text(tr("打开发布页"), color = colors.primaryStrong)
                        }
                    } else {
                        TextButton(
                            onClick = { controller.downloadAndInstallUpdate() },
                            enabled = !controller.updateDownloading,
                        ) {
                            Text(
                                text = if (controller.updateDownloading) tr("下载中…") else tr("下载并安装"),
                                color = colors.primaryStrong,
                            )
                        }
                    }
                },
                dismissButton = {
                    TextButton(
                        onClick = { controller.dismissUpdateDialog() },
                        enabled = !controller.updateDownloading,
                    ) {
                        Text(tr("稍后"), color = colors.muted)
                    }
                },
                containerColor = colors.surface,
                titleContentColor = colors.text,
                textContentColor = colors.text,
            )
        }
    }
    }
}

@Composable
fun LibraryScreen(controller: LiteMdController) {
    val colors = LocalLiteColors.current
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) controller.openUri(uri, persist = true)
    }
    val folderPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) controller.pickFolderTree(uri)
    }
    val recent = controller.recentFiles
    val resume = recent.maxByOrNull { it.lastOpenedAt }
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(colors.readingPaper),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp)
                .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "LiteMD",
                modifier = Modifier.weight(1f).padding(start = 12.dp),
                style = LiteType.sans.let { androidx.compose.ui.text.TextStyle(fontFamily = it, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, color = colors.readingInk) },
            )
            IconButton(onClick = { controller.openSettings() }, modifier = Modifier.size(44.dp)) {
                Icon(Icons.Default.Settings, contentDescription = tr("设置"), tint = colors.readingInk)
            }
        }
        Column(
            modifier = Modifier
                .weight(1f)
                .verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, bottom = 12.dp),
        ) {
            Text(
                text = tr("书库 · %d 个文件", recent.size),
                color = colors.primary,
                fontSize = 11.sp,
                fontWeight = FontWeight.SemiBold,
                letterSpacing = 1.5.sp,
            )
            Spacer(Modifier.height(6.dp))
            Text(
                text = tr("安静地读。"),
                fontFamily = LiteType.serif,
                fontSize = 30.sp,
                lineHeight = 39.sp,
                fontWeight = FontWeight.SemiBold,
                color = colors.readingInk,
            )
            Spacer(Modifier.height(4.dp))
            Text(
                text = tr("打开一份文档，剩下的交给纸和光。"),
                fontSize = 14.sp,
                lineHeight = 21.sp,
                color = colors.muted,
            )
            Spacer(Modifier.height(18.dp))

            if (resume != null) {
                val percent = controller.percentFor(resume.documentId)
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(20.dp))
                        .background(colors.hero)
                        .clickable { controller.openRecent(resume) }
                        .padding(start = 18.dp, end = 18.dp, top = 18.dp, bottom = 12.dp),
                ) {
                    Text(
                        text = tr("继续阅读"),
                        color = colors.heroAccent,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 1.5.sp,
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(
                        text = resume.title.ifBlank { tr("未命名文档") },
                        color = colors.heroInk,
                        fontFamily = LiteType.serif,
                        fontSize = 24.sp,
                        lineHeight = 32.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Spacer(Modifier.height(3.dp))
                    Text(
                        text = tr("已读 %d%%", percent.toInt()),
                        color = colors.heroMuted,
                        fontSize = 11.sp,
                    )
                    Spacer(Modifier.height(14.dp))
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(3.dp)
                            .clip(RoundedCornerShape(50))
                            .background(colors.heroLine),
                    ) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth((percent / 100.0).toFloat().coerceIn(0f, 1f))
                                .height(3.dp)
                                .background(colors.heroAccent),
                        )
                    }
                    Spacer(Modifier.height(4.dp))
                    Row(
                        modifier = Modifier.fillMaxWidth().height(44.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = tr("继续阅读"),
                            color = colors.heroInk,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Spacer(Modifier.width(4.dp))
                        Text("›", color = colors.heroAccent, fontSize = 18.sp)
                    }
                }
            } else {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(20.dp))
                        .background(colors.hero)
                        .padding(20.dp),
                ) {
                    Text(
                        text = tr("开始阅读"),
                        color = colors.heroAccent,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 1.5.sp,
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(
                        text = tr("还没有最近文件"),
                        color = colors.heroInk,
                        fontFamily = LiteType.serif,
                        fontSize = 24.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(
                        text = tr("从本机选择一份 Markdown 文档，或使用电脑传书。"),
                        color = colors.heroMuted,
                        fontSize = 12.sp,
                        lineHeight = 19.sp,
                    )
                }
            }
            Spacer(Modifier.height(22.dp))

            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 2.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.Bottom,
            ) {
                Text(
                    text = tr("最近"),
                    color = colors.muted,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 1.3.sp,
                )
                Text(text = tr("%d 个文件", recent.size), color = colors.muted, fontSize = 11.sp)
            }
            Spacer(Modifier.height(8.dp))

            if (recent.isEmpty()) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(16.dp))
                        .background(colors.surface)
                        .border(1.dp, colors.line.copy(alpha = 0.55f), RoundedCornerShape(16.dp))
                        .padding(18.dp),
                ) {
                    Text(tr("还没有阅读记录"), color = colors.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                    Spacer(Modifier.height(4.dp))
                    Text(
                        text = tr("打开的文档会出现在这里，方便下次继续。"),
                        color = colors.muted,
                        fontSize = 12.sp,
                        lineHeight = 18.sp,
                    )
                }
            } else {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(16.dp))
                        .background(colors.surface)
                        .border(1.dp, colors.line.copy(alpha = 0.55f), RoundedCornerShape(16.dp))
                        .padding(horizontal = 14.dp),
                ) {
                    recent.forEachIndexed { index, entry ->
                        RecentRow(
                            entry = entry,
                            percent = controller.percentFor(entry.documentId),
                            showDivider = index != recent.lastIndex,
                            onOpen = { controller.openRecent(entry) },
                            onTogglePin = { controller.togglePin(entry) },
                            onRemove = { controller.removeRecent(entry) },
                        )
                    }
                }
            }
            Spacer(Modifier.height(18.dp))

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(colors.surface)
                    .border(1.dp, colors.line.copy(alpha = 0.55f), RoundedCornerShape(16.dp))
                    .clickable { folderPicker.launch(null) }
                    .padding(horizontal = 14.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .size(38.dp)
                        .clip(RoundedCornerShape(11.dp))
                        .background(colors.primary.copy(alpha = 0.13f)),
                    contentAlignment = Alignment.Center,
                ) {
                    Text("▤", color = colors.primary, fontSize = 20.sp, fontWeight = FontWeight.Bold)
                }
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = if (controller.folderTreeUri == null) tr("浏览文件夹") else tr("更换文件夹"),
                        color = colors.text,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.Medium,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(
                        text = controller.folderName?.let { tr("%s · %d 个文件", it, controller.folderEntries.size) }
                            ?: tr("授权一个文件夹，列出其中的 Markdown 文档"),
                        color = colors.muted,
                        fontSize = 11.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Text("›", color = colors.muted, fontSize = 20.sp)
            }
            if (controller.folderTreeUri != null) {
                Spacer(Modifier.height(8.dp))
                when {
                    controller.folderLoading -> Text(
                        text = tr("正在读取文件夹…"),
                        color = colors.muted,
                        fontSize = 12.sp,
                        modifier = Modifier.padding(horizontal = 4.dp, vertical = 6.dp),
                    )
                    controller.folderEntries.isEmpty() -> Text(
                        text = tr("这个文件夹里还没有 Markdown 文档"),
                        color = colors.muted,
                        fontSize = 12.sp,
                        modifier = Modifier.padding(horizontal = 4.dp, vertical = 6.dp),
                    )
                    else -> Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(16.dp))
                            .background(colors.surface)
                            .border(1.dp, colors.line.copy(alpha = 0.55f), RoundedCornerShape(16.dp))
                            .padding(horizontal = 14.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth().padding(top = 10.dp, bottom = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = controller.folderName ?: tr("已授权文件夹"),
                                color = colors.muted,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                                modifier = Modifier.weight(1f),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = tr("清除授权"),
                                color = colors.primary,
                                fontSize = 11.sp,
                                modifier = Modifier
                                    .clickable { controller.clearFolder() }
                                    .padding(6.dp),
                            )
                        }
                        controller.folderEntries.forEachIndexed { index, entry ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable { controller.openFolderEntry(entry) }
                                    .padding(vertical = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(38.dp)
                                        .clip(RoundedCornerShape(11.dp))
                                        .background(colors.surface2)
                                        .border(1.dp, colors.line.copy(alpha = 0.55f), RoundedCornerShape(11.dp)),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text("MD", color = colors.muted, fontSize = 10.sp, fontWeight = FontWeight.Bold)
                                }
                                Spacer(Modifier.width(11.dp))
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = entry.name,
                                        color = colors.text,
                                        fontSize = 14.sp,
                                        fontWeight = FontWeight.Medium,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    if (entry.relativePath != entry.name) {
                                        Text(
                                            text = entry.relativePath,
                                            color = colors.muted,
                                            fontSize = 11.sp,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                }
                                Text("›", color = colors.muted, fontSize = 20.sp)
                            }
                            if (index != controller.folderEntries.lastIndex) {
                                Box(Modifier.fillMaxWidth().height(1.dp).background(colors.line.copy(alpha = 0.35f)))
                            }
                        }
                        Spacer(Modifier.height(4.dp))
                    }
                }
            }
            Spacer(Modifier.height(10.dp))

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(colors.surface)
                    .border(1.dp, colors.line.copy(alpha = 0.55f), RoundedCornerShape(16.dp))
                    .clickable { controller.openTransfer() }
                    .padding(horizontal = 14.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .size(38.dp)
                        .clip(RoundedCornerShape(11.dp))
                        .background(colors.primary.copy(alpha = 0.13f)),
                    contentAlignment = Alignment.Center,
                ) {
                    Text("⇄", color = colors.primary, fontSize = 20.sp, fontWeight = FontWeight.Bold)
                }
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(tr("电脑传书"), color = colors.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                    Spacer(Modifier.height(2.dp))
                    Text(
                        text = tr("在电脑浏览器打开链接，拖入 Markdown 文件"),
                        color = colors.muted,
                        fontSize = 11.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Text("›", color = colors.muted, fontSize = 20.sp)
            }
            Spacer(Modifier.height(8.dp))
        }
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .background(colors.readingPaper)
                .padding(horizontal = 20.dp, vertical = 10.dp),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(50.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .background(colors.primary)
                    .clickable { picker.launch(arrayOf("text/markdown", "text/plain", "application/octet-stream")) },
                contentAlignment = Alignment.Center,
            ) {
                Text(tr("打开文件"), color = colors.primaryInk, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

@Composable
private fun RecentRow(
    entry: RecentFile,
    percent: Double,
    showDivider: Boolean,
    onOpen: () -> Unit,
    onTogglePin: () -> Unit,
    onRemove: () -> Unit,
) {
    val colors = LocalLiteColors.current
    Column {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable { onOpen() }
                .padding(vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(38.dp)
                    .clip(RoundedCornerShape(11.dp))
                    .background(colors.surface2)
                    .border(1.dp, colors.line.copy(alpha = 0.55f), RoundedCornerShape(11.dp)),
                contentAlignment = Alignment.Center,
            ) {
                Text("MD", color = colors.muted, fontSize = 10.sp, fontWeight = FontWeight.Bold, letterSpacing = 0.5.sp)
            }
            Spacer(Modifier.width(11.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = entry.title.ifBlank { tr("未命名文档") },
                    color = colors.text,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    text = tr("已读 %d%%", percent.toInt()),
                    color = colors.muted,
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            IconButton(onClick = onTogglePin, modifier = Modifier.size(44.dp)) {
                Icon(
                    imageVector = Icons.Default.Star,
                    contentDescription = if (entry.pinned) tr("取消置顶") else tr("置顶"),
                    tint = if (entry.pinned) colors.primary else colors.line,
                    modifier = Modifier.size(18.dp),
                )
            }
        }
        if (showDivider) {
            Box(Modifier.fillMaxWidth().height(1.dp).background(colors.line.copy(alpha = 0.35f)))
        }
    }
}
