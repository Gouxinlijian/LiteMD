package com.litemd.reader

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowBack
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import android.widget.Toast

@Composable
fun TransferScreen(controller: LiteMdController) {
    val colors = LocalLiteColors.current
    val context = LocalContext.current
    BackHandler { controller.navigate(Screen.Library) }

    LaunchedEffect(Unit) { controller.openTransfer() }
    DisposableEffect(Unit) {
        onDispose { controller.stopTransfer() }
    }

    Column(modifier = Modifier.fillMaxSize().background(colors.readingPaper)) {
        Row(
            modifier = Modifier.fillMaxWidth().height(48.dp).padding(horizontal = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(
                onClick = { controller.navigate(Screen.Library) },
                modifier = Modifier.size(44.dp),
            ) {
                Icon(Icons.Default.ArrowBack, contentDescription = tr("返回"), tint = colors.readingInk)
            }
            Text(
                text = tr("电脑传书"),
                color = colors.readingInk,
                fontSize = 17.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.padding(start = 2.dp),
            )
        }

        Column(
            modifier = Modifier
                .weight(1f)
                .verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, bottom = 28.dp),
        ) {
            StatusChip(
                text = when {
                    controller.transferRunning -> tr("服务已开启 · 等待接收")
                    else -> tr("服务启动中…")
                },
                running = controller.transferRunning,
            )
            Spacer(Modifier.height(20.dp))
            Text(
                text = tr("在电脑上打开\n这个地址"),
                color = colors.readingInk,
                fontFamily = LiteType.serif,
                fontSize = 30.sp,
                fontWeight = FontWeight.Bold,
                lineHeight = 41.sp,
            )
            Spacer(Modifier.height(14.dp))
            Text(
                text = tr("手机和电脑连在同一个 Wi-Fi 下，在电脑浏览器里打开下面的地址，把 Markdown 文件拖进去即可。"),
                color = colors.readingMuted,
                fontSize = 14.sp,
                lineHeight = 25.sp,
            )
            Spacer(Modifier.height(24.dp))

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(14.dp))
                    .background(colors.surface)
                    .border(1.dp, colors.line, RoundedCornerShape(14.dp)),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = controller.transferUrl ?: tr("正在获取本机地址…"),
                    color = colors.readingInk,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 14.sp,
                    modifier = Modifier.weight(1f).padding(horizontal = 14.dp, vertical = 16.dp),
                )
                Spacer(Modifier.width(4.dp))
                val url = controller.transferUrl
                Box(
                    modifier = Modifier
                        .height(44.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .clickable(enabled = url != null) {
                            if (url != null) {
                                val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                                clipboard.setPrimaryClip(ClipData.newPlainText(tr("LiteMD 传书地址"), url))
                                Toast.makeText(context, tr("地址已复制"), Toast.LENGTH_SHORT).show()
                            }
                        }
                        .padding(horizontal = 12.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = tr("复制"),
                        color = if (url != null) colors.primary else colors.muted,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }
            Spacer(Modifier.height(13.dp))
            Text(
                text = tr("在电脑浏览器中直接输入上方地址，无需安装任何软件。"),
                color = colors.muted,
                fontSize = 12.sp,
                lineHeight = 18.sp,
                modifier = Modifier.padding(horizontal = 4.dp),
            )
            Spacer(Modifier.height(24.dp))

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(colors.surface)
                    .border(1.dp, colors.line.copy(alpha = 0.55f), RoundedCornerShape(16.dp))
                    .padding(16.dp),
                verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(13.dp),
            ) {
                StepRow(1, tr("在电脑浏览器打开上方地址，手机无需安装额外软件"))
                StepRow(2, tr("把 .md 文件拖进网页，或点击网页选择文件"))
                StepRow(3, tr("手机上会自动打开收到的文档，阅读记录照常保存"))
            }
            Spacer(Modifier.height(26.dp))

            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(tr("传书服务"), color = colors.text, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                    Spacer(Modifier.height(3.dp))
                    Text(
                        tr("离开页面后停止，不会在后台驻留"),
                        color = colors.muted,
                        fontSize = 11.5.sp,
                    )
                }
                Switch(
                    checked = controller.transferRunning,
                    onCheckedChange = { enabled ->
                        if (enabled) controller.startTransfer() else controller.stopTransfer()
                    },
                    colors = SwitchDefaults.colors(
                        checkedThumbColor = colors.surface,
                        checkedTrackColor = colors.primary,
                        uncheckedThumbColor = colors.surface,
                        uncheckedTrackColor = colors.line,
                        uncheckedBorderColor = Color.Transparent,
                        checkedBorderColor = Color.Transparent,
                    ),
                )
            }

            val received = controller.transferReceived
            if (received.isNotEmpty()) {
                Spacer(Modifier.height(20.dp))
                Text(tr("本次已接收"), color = colors.muted, fontSize = 11.sp, fontWeight = FontWeight.SemiBold)
                Spacer(Modifier.height(8.dp))
                Column(verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(6.dp)) {
                    received.takeLast(5).forEach { file ->
                        Text(
                            text = "· ${file.name}",
                            color = colors.text,
                            fontSize = 13.sp,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun StatusChip(text: String, running: Boolean) {
    val colors = LocalLiteColors.current
    Row(
        modifier = Modifier
            .clip(RoundedCornerShape(50))
            .background(if (running) colors.primary.copy(alpha = 0.12f) else colors.surface2)
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(6.dp)
                .clip(RoundedCornerShape(50))
                .background(if (running) colors.success else colors.muted),
        )
        Spacer(Modifier.width(7.dp))
        Text(
            text = text,
            color = if (running) colors.primaryStrong else colors.muted,
            fontSize = 11.sp,
            fontWeight = FontWeight.Medium,
        )
    }
}

@Composable
private fun StepRow(index: Int, text: String) {
    val colors = LocalLiteColors.current
    Row(verticalAlignment = Alignment.Top) {
        Text(
            text = index.toString().padStart(2, '0'),
            color = colors.primary,
            fontSize = 11.sp,
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 1.sp,
            modifier = Modifier.width(28.dp).padding(top = 3.dp),
        )
        Text(
            text = text,
            color = colors.muted,
            fontSize = 13.sp,
            lineHeight = 21.sp,
            modifier = Modifier.weight(1f),
        )
    }
}
