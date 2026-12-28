# LiteMD

**LiteMD 是一个用 Rust 构建内核、专注阅读本地 Markdown 的轻量跨平台阅读器。**

打开电脑或手机里的 `.md` 文档，专注阅读，不被编辑器、账号和同步服务打扰。它会记住你读到哪里、收藏重要章节，并帮你快速找到最近看过的内容。

<p align="center">
  <a href="https://github.com/Gouxinlijian/LiteMD/releases/latest">
    <img src="https://img.shields.io/badge/macOS-Download-000000?style=for-the-badge&logo=apple&logoColor=white" alt="下载 macOS 版">
  </a>
  <a href="https://github.com/Gouxinlijian/LiteMD/releases/latest">
    <img src="https://img.shields.io/badge/Android-Download-3DDC84?style=for-the-badge&logo=android&logoColor=white" alt="下载 Android 版">
  </a>
</p>

点击按钮进入最新 Release 页面，在 **Assets** 中下载对应平台的文件。

> [!NOTE]
> LiteMD 当前处于重构后的早期版本：支持 Windows、macOS、Android，iOS 暂未支持。本次 Release 提供 macOS 与 Android 安装包，Windows 安装包待 Windows 环境构建后补充。重构版与旧版的数据格式和 Android 安装签名不兼容，如设备上已有旧版，请先卸载旧版再安装；旧阅读记录不会自动迁移。

## 界面预览

![LiteMD macOS 阅读界面](docs/screenshots/macos-reader.png)

| 文内搜索与命中高亮（macOS） | Android 阅读界面 |
|:---:|:---:|
| ![LiteMD 搜索与高亮](docs/screenshots/macos-search.png) | ![LiteMD Android 阅读界面](docs/screenshots/android-reader.png) |

## 软件介绍

LiteMD 由 Rust 核心与三端原生界面组成：Markdown 解析、全文搜索、本地存储和更新逻辑使用 Rust，macOS 使用 SwiftUI，Windows 使用 WinUI，Android 使用 Jetpack Compose。它在离线状态下工作，不要求登录，也不会上传你的文档。

很多 Markdown 文档本来是用来读的：README、技术文档、课程笔记、电子书、项目资料。但真正想安静读完一份文档时，往往会遇到这些问题：

- 打开编辑器阅读太笨重，还容易手滑改到文件；
- 用浏览器打开本地 Markdown 不方便，目录、进度和书签常常缺失；
- 在线 Markdown 阅读工具需要上传文档，既麻烦也担心隐私；
- 长文档读一半退出后，下次很难回到原来的位置；
- 不同平台上的阅读体验不一致。

LiteMD 只做一件事：**把本地 Markdown 当作一本书来读**。它不要求登录，不把文档传到云端，也不会修改你的源文件。

## 你可以用它做什么

### 专注阅读

- 打开本地 `.md`、`.markdown`、`.mdown`、`.mkd` 文件
- 清晰渲染标题、段落、列表、引用、表格、代码块和常见行内格式
- 代码高亮、正文图片显示（本地相对路径、`file://` 和 `http(s)` 图片）
- 支持 `[TOC]` 自动目录
- macOS 支持全屏阅读（`F11` 或阅读菜单）
- Windows 重复启动时会激活已有窗口并打开文档

### 不丢阅读位置

- 自动记录每篇文档的阅读进度
- 重新打开时回到上次阅读位置
- 目录大纲与章节跳转
- 书签收藏
- 最近文件列表，可置顶常用文档

### 快速找到内容

- 文内全文搜索
- Android 文件夹授权浏览：选择文件夹后递归列出其中的 Markdown 文档

### 按自己的习惯阅读

- 浅色、深色、跟随系统主题
- 字体、字号、行距、内容宽度、代码高亮设置
- 阅读设置自动保存到本机
- 界面支持简体中文 / English 切换

### Android 传书

- 局域网传输：在电脑浏览器中打开页面，把 Markdown 文件传到手机
- 支持从系统分享菜单把 Markdown 文件或文本导入 LiteMD

## 下载

| 平台 | 系统要求 | 下载文件 |
|------|----------|----------|
| Windows x64 / ARM64 | Windows 10 19041 及以上 | 暂未提供；可在 Windows 环境用 `apps/windows/build.ps1` 构建 |
| macOS | macOS 13 及以上（Apple Silicon） | `LiteMD-<版本>-macos.dmg` |
| Android | Android 8.0 及以上，arm64 设备 | `LiteMD-<版本>-arm64.apk` |

> 具体文件名以 Release 页面实际提供的 Assets 为准。

## 安装说明

### Windows

1. 下载对应的 `*-setup.exe` 安装包；
2. 双击运行，按安装向导完成安装；
3. 安装后会创建开始菜单、桌面快捷方式，并关联 Markdown 文件；
4. 后续版本直接运行新的安装包即可覆盖升级。

安装包目前未做代码签名，首次运行时可能出现 SmartScreen 提示。确认文件来自本项目的 Releases 页面后，可选择“更多信息 → 仍要运行”。

### macOS

1. 下载 `*.dmg`；
2. 打开磁盘镜像，把 LiteMD 拖入“应用程序”；
3. 首次打开如果被 Gatekeeper 拦截，可右键点击 LiteMD 选择“打开”，或在“系统设置 → 隐私与安全性”中允许打开。

当前 macOS 包使用 ad-hoc 签名、未做 Apple 公证。

### Android

1. 下载 `*-arm64.apk`；
2. 允许浏览器或文件管理器安装未知来源应用；
3. 按提示完成安装。首次安装后如需在应用内下载更新，也需要允许 LiteMD 安装未知应用。

## 数据与隐私

- 不需要账号，不需要联网即可阅读本地文档
- 阅读进度、书签、最近文件和偏好设置只保存在本机
- 不会上传你的文档
- Android 局域网传书只在你主动开启时运行，仅用于当前局域网访问
- 仅在开启检查更新时访问 GitHub Releases 获取版本信息；可在设置中关闭自动检查更新

## 当前状态

- macOS、Android 已完成构建与运行验证，安装包已提供
- Windows 端已实现源码与构建脚本，安装包待 Windows 环境构建与验证
- iOS 暂缓，当前版本暂不支持
- 当前安装包使用本地/自签名方式分发，尚未做正式代码签名和公证

## 反馈

发现问题或有功能建议，欢迎在 [GitHub Issues](https://github.com/Gouxinlijian/LiteMD/issues) 反馈。
