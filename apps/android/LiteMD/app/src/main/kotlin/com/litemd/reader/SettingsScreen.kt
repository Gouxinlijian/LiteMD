package com.litemd.reader

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt

@Composable
fun SettingsScreen(controller: LiteMdController) {
    val colors = LocalLiteColors.current
    val prefs = controller.prefs
    BackHandler { controller.closeSettings() }
    Column(modifier = Modifier.fillMaxSize().background(colors.readingPaper)) {
        Row(
            modifier = Modifier.fillMaxWidth().height(48.dp).padding(horizontal = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = { controller.closeSettings() }, modifier = Modifier.size(44.dp)) {
                Icon(Icons.Default.ArrowBack, contentDescription = tr("返回"), tint = colors.readingInk)
            }
            Text(
                text = tr("阅读设置"),
                color = colors.readingInk,
                fontSize = 17.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.weight(1f).padding(start = 2.dp),
            )
            Box(
                modifier = Modifier
                    .size(44.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .clickable { controller.closeSettings() },
                contentAlignment = Alignment.Center,
            ) {
                Text(tr("完成"), color = colors.primary, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            }
        }
        Column(
            modifier = Modifier
                .weight(1f)
                .verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
        ) {
            GroupTitle(tr("外观"))
            SettingCard {
                SettingRow(
                    title = tr("主题"),
                    subtitle = tr("浅色、深色，或跟随系统"),
                ) {
                    Segmented(
                        options = listOf(tr("浅色") to ThemePreference.Light, tr("深色") to ThemePreference.Dark, tr("跟随") to ThemePreference.System),
                        selected = prefs.theme,
                        onSelected = { controller.updatePrefs { p -> p.copy(theme = it) } },
                    )
                }
                SettingRow(
                    title = tr("界面语言"),
                    subtitle = tr("设置、菜单与提示文字"),
                ) {
                    Segmented(
                        options = listOf(tr("中文") to "zh-CN", "English" to "en"),
                        selected = prefs.language,
                        onSelected = { controller.updatePrefs { p -> p.copy(language = it) } },
                    )
                }
            }

            Spacer(Modifier.height(16.dp))
            GroupTitle(tr("阅读"))
            SettingCard {
                SettingRow(
                    title = tr("正文字体"),
                    subtitle = tr("标题层级不随字体变化"),
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                        listOf(tr("宋体") to "serif", tr("雅黑") to "yahei", tr("黑体") to "sans", tr("等宽") to "mono").forEach { (label, value) ->
                            val active = (prefs.fontFamily.ifEmpty { "serif" }) == value
                            Box(
                                modifier = Modifier
                                    .height(44.dp)
                                    .clip(RoundedCornerShape(9.dp))
                                    .background(if (active) colors.surface else Color.Transparent)
                                    .clickable { controller.updatePrefs { p -> p.copy(fontFamily = value) } }
                                    .padding(horizontal = 9.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text(
                                    text = label,
                                    color = if (active) colors.primaryStrong else colors.muted,
                                    fontSize = 12.sp,
                                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                                )
                            }
                        }
                    }
                }
                SettingRow(
                    title = tr("字号"),
                    subtitle = tr("正文与界面文字同步缩放"),
                ) {
                    Row(
                        modifier = Modifier
                            .clip(RoundedCornerShape(12.dp))
                            .border(1.dp, colors.line, RoundedCornerShape(12.dp))
                            .background(colors.surface),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        StepperButton("−") {
                            controller.updatePrefs { p -> p.copy(fontSize = (p.fontSize - 1).coerceIn(12.0, 28.0)) }
                        }
                        Text(
                            text = "${prefs.fontSize.roundToInt()} px",
                            color = colors.text,
                            fontSize = 12.sp,
                            modifier = Modifier.width(42.dp),
                        )
                        StepperButton("+") {
                            controller.updatePrefs { p -> p.copy(fontSize = (p.fontSize + 1).coerceIn(12.0, 28.0)) }
                        }
                    }
                }
                SettingRow(
                    title = tr("行距"),
                    subtitle = tr("段内行与行的距离"),
                ) {
                    var localValue by remember(prefs.lineHeight) { mutableStateOf(prefs.lineHeight.toFloat()) }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Slider(
                            value = localValue,
                            onValueChange = { localValue = it },
                            onValueChangeFinished = {
                                controller.updatePrefs { p -> p.copy(lineHeight = (localValue * 10).roundToInt() / 10.0) }
                            },
                            valueRange = 1.4f..2.2f,
                            steps = 7,
                            modifier = Modifier.width(116.dp),
                            colors = SliderDefaults.colors(
                                thumbColor = colors.primary,
                                activeTrackColor = colors.primary,
                                inactiveTrackColor = colors.line,
                            ),
                        )
                        Spacer(Modifier.width(4.dp))
                        Text(
                            text = String.format("%.1f", localValue),
                            color = colors.muted,
                            fontSize = 11.sp,
                            modifier = Modifier.width(30.dp),
                        )
                    }
                }
                SettingRow(
                    title = tr("内容宽度"),
                    subtitle = tr("默认跟随屏幕，可限制为 800 px"),
                ) {
                    var localValue by remember(prefs.contentWidth) { mutableStateOf(prefs.contentWidth.toFloat()) }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Slider(
                            value = localValue,
                            onValueChange = { localValue = it },
                            onValueChangeFinished = {
                                controller.updatePrefs { p -> p.copy(contentWidth = localValue.toDouble()) }
                            },
                            valueRange = 600f..1200f,
                            steps = 14,
                            modifier = Modifier.width(116.dp),
                            colors = SliderDefaults.colors(
                                thumbColor = colors.primary,
                                activeTrackColor = colors.primary,
                                inactiveTrackColor = colors.line,
                            ),
                        )
                        Spacer(Modifier.width(4.dp))
                        Text(
                            text = localValue.roundToInt().toString(),
                            color = colors.muted,
                            fontSize = 11.sp,
                            modifier = Modifier.width(30.dp),
                        )
                    }
                }
                SettingRow(
                    title = tr("代码高亮"),
                    subtitle = tr("关闭后代码保持等宽与缩进"),
                ) {
                    LiteSwitch(checked = prefs.codeHighlight) {
                        controller.updatePrefs { p -> p.copy(codeHighlight = it) }
                    }
                }
            }

            Spacer(Modifier.height(16.dp))
            GroupTitle(tr("通用"))
            SettingCard {
                SettingRow(
                    title = tr("自动检查更新"),
                    subtitle = tr("启动后每天最多检查一次"),
                ) {
                    LiteSwitch(checked = prefs.autoCheckUpdates) {
                        controller.updatePrefs { p -> p.copy(autoCheckUpdates = it) }
                    }
                }
                SettingRow(
                    title = tr("检查更新"),
                    subtitle = when {
                        controller.updateDownloading -> tr("正在下载更新…")
                        controller.updateChecking -> tr("正在检查…")
                        controller.availableUpdate?.hasUpdate == true -> tr("发现新版本 %s", controller.availableUpdate?.latestVersion ?: "")
                        else -> tr("从 GitHub Releases 获取最新版本")
                    },
                ) {
                    Box(
                        modifier = Modifier
                            .height(44.dp)
                            .clip(RoundedCornerShape(9.dp))
                            .background(colors.surface2)
                            .clickable(enabled = !controller.updateChecking && !controller.updateDownloading) {
                                controller.checkForUpdates(manual = true)
                            }
                            .padding(horizontal = 12.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = if (controller.updateChecking) tr("检查中…") else tr("检查更新"),
                            color = colors.primaryStrong,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
                val update = controller.availableUpdate
                if (update != null && update.hasUpdate) {
                    SettingRow(
                        title = tr("发现新版本 %s", update.latestVersion),
                        subtitle = update.assetName ?: "GitHub Releases",
                    ) {
                        Box(
                            modifier = Modifier
                                .height(44.dp)
                                .clip(RoundedCornerShape(9.dp))
                                .background(colors.primary)
                                .clickable(enabled = !controller.updateDownloading) {
                                    controller.downloadAndInstallUpdate()
                                }
                                .padding(horizontal = 12.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = if (controller.updateDownloading) tr("下载中…") else tr("下载并安装"),
                                color = colors.primaryInk,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                    }
                }
            }

            Spacer(Modifier.height(18.dp))
            Text(
                text = tr("更改会自动保存到本机 · LiteMD 0.1.0"),
                color = colors.muted,
                fontSize = 11.sp,
                lineHeight = 18.sp,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
            )
        }
    }
}

@Composable
private fun GroupTitle(text: String) {
    val colors = LocalLiteColors.current
    Text(
        text = text,
        color = colors.muted,
        fontSize = 11.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = 1.4.sp,
        modifier = Modifier.padding(start = 4.dp, top = 10.dp, bottom = 8.dp),
    )
}

@Composable
private fun SettingCard(content: @Composable () -> Unit) {
    val colors = LocalLiteColors.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(colors.surface)
            .border(1.dp, colors.line.copy(alpha = 0.55f), RoundedCornerShape(16.dp)),
    ) {
        content()
    }
}

@Composable
private fun SettingRow(
    title: String,
    subtitle: String,
    trailing: @Composable () -> Unit,
) {
    val colors = LocalLiteColors.current
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
            Text(text = title, color = colors.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
            Spacer(Modifier.height(2.dp))
            Text(text = subtitle, color = colors.muted, fontSize = 11.sp, lineHeight = 16.sp)
        }
        trailing()
    }
}

@Composable
private fun <T> Segmented(
    options: List<Pair<String, T>>,
    selected: T,
    onSelected: (T) -> Unit,
) {
    val colors = LocalLiteColors.current
    Row(
        modifier = Modifier
            .clip(RoundedCornerShape(11.dp))
            .background(colors.surface2)
            .padding(2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        options.forEach { (label, value) ->
            val active = selected == value
            Box(
                modifier = Modifier
                    .height(40.dp)
                    .clip(RoundedCornerShape(9.dp))
                    .background(if (active) colors.surface else Color.Transparent)
                    .clickable { onSelected(value) }
                    .padding(horizontal = 9.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = label,
                    color = if (active) colors.primaryStrong else colors.muted,
                    fontSize = 12.sp,
                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                )
            }
        }
    }
}

@Composable
private fun StepperButton(label: String, onClick: () -> Unit) {
    val colors = LocalLiteColors.current
    Box(
        modifier = Modifier.size(44.dp).clickable { onClick() },
        contentAlignment = Alignment.Center,
    ) {
        Text(label, color = colors.muted, fontSize = 18.sp)
    }
}

@Composable
private fun LiteSwitch(checked: Boolean, onChange: (Boolean) -> Unit) {
    val colors = LocalLiteColors.current
    Switch(
        checked = checked,
        onCheckedChange = onChange,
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
