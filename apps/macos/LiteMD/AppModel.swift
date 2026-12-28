import AppKit
import Foundation
import SwiftUI
import UniformTypeIdentifiers

@MainActor
final class ReadingPosition: ObservableObject {
    @Published var percent: Double = 0
    @Published var anchor: String?
}

@MainActor
final class AppModel: ObservableObject {
    @Published var prefs = Preferences()
    @Published private(set) var recentEntries: [RecentFile] = []
    @Published private(set) var progressEntries: [ReadingProgress] = []
    @Published private(set) var bookmarks: [Bookmark] = []
    @Published private(set) var document: RenderDocument?
    @Published private(set) var meta: DocumentMeta?
    @Published private(set) var currentURL: URL?
    private(set) var documentCharacterCount = 0

    @Published var sidebarTab: SidebarTab = .toc
    @Published var sidebarVisible = true
    @Published var searchVisible = false
    @Published var searchQuery = ""
    @Published private(set) var searchMatches: [SearchMatch] = []
    @Published var currentMatchIndex = 0
    @Published var restoreRequest: RestoreRequest?
    @Published var scrollTarget: ScrollTarget?
    @Published var settingsPresented = false
    @Published var toast: String?
    let readingPosition = ReadingPosition()
    private var visibleBlockIndex = 0
    private var lastLiveBlockIndex = -1
    @Published var updateChecking = false
    @Published var availableUpdate: UpdateInfo?
    @Published var updatePresented = false
    @Published var updateDownloading = false
    @Published var updateDownloadProgress: Double?

    private let rootURL: URL
    private static let sidebarVisibleKey = "litemd.sidebarHidden"
    private var lastSavedPercent: Double = 0
    private var lastSavedAnchor: String?
    private var lastProgressError: String?
    private var toastToken = UUID()
    private var documentHandle: DocumentHandle?
    private var searchHandle: SearchHandle?
    private var searchTask: Task<Void, Never>?
    private var searchDebounceTask: Task<Void, Never>?
    private var searchGeneration = 0
    private var fullScreenMonitor: Any?
    private var updateDownloadHandle: DownloadHandle?
    private var updatePollTask: Task<Void, Never>?
    private var pendingProgress: ReadingProgress?
    private var progressSaveTask: Task<Void, Never>?

    init() {
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        rootURL = support.appendingPathComponent("LiteMD", isDirectory: true)
        try? FileManager.default.createDirectory(at: rootURL, withIntermediateDirectories: true)
        if UserDefaults.standard.object(forKey: Self.sidebarVisibleKey) != nil {
            sidebarVisible = !UserDefaults.standard.bool(forKey: Self.sidebarVisibleKey)
        }
        loadAll()
    }

    var rootPath: String { rootURL.path }

    func revealDataDirectory() {
        NSWorkspace.shared.activateFileViewerSelecting([rootURL])
    }

    func revealInFinder(_ path: String) {
        let url = URL(fileURLWithPath: path)
        if FileManager.default.fileExists(atPath: path) {
            NSWorkspace.shared.activateFileViewerSelecting([url])
            return
        }
        let parent = url.deletingLastPathComponent()
        if FileManager.default.fileExists(atPath: parent.path) {
            NSWorkspace.shared.activateFileViewerSelecting([parent])
        } else {
            showToast(tr("文件已不存在"))
        }
    }

    func revealCurrentDocument() {
        guard let currentURL else {
            showToast(tr("请先打开文档"))
            return
        }
        revealInFinder(currentURL.path)
    }

    var hasDocument: Bool { document != nil }

    func installFullScreenShortcut() {
        guard fullScreenMonitor == nil else { return }
        fullScreenMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            if event.keyCode == 103 &&
                event.modifierFlags.intersection([.command, .option, .control, .shift]).isEmpty {
                NSApp.keyWindow?.toggleFullScreen(nil)
                return nil
            }
            return event
        }
    }

    // MARK: - Updates

    private static let updateCheckKey = "litemd.lastUpdateCheck"

    func maybeAutoCheckForUpdates() {
        guard prefs.autoCheckUpdates else { return }
        let last = UserDefaults.standard.double(forKey: Self.updateCheckKey)
        if last > 0 && Date().timeIntervalSince1970 - last < 86_400 { return }
        checkForUpdates(manual: false)
    }

    func checkForUpdates(manual: Bool) {
        guard !updateChecking && !updateDownloading else { return }
        guard let url = URL(string: "https://api.github.com/repos/Gouxinlijian/LiteMD/releases/latest") else {
            if manual { showInfoAlert(title: tr("检查更新失败"), message: tr("更新地址无效。")) }
            return
        }
        updateChecking = true
        var request = URLRequest(url: url)
        request.setValue("LiteMD/0.1.0", forHTTPHeaderField: "User-Agent")
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        URLSession.shared.dataTask(with: request) { [weak self] data, response, error in
            Task { @MainActor in
                guard let self else { return }
                self.updateChecking = false
                if let error {
                    if manual { self.showInfoAlert(title: tr("检查更新失败"), message: error.localizedDescription) }
                    return
                }
                guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode),
                      let data, let releaseJson = String(data: data, encoding: .utf8) else {
                    if manual { self.showInfoAlert(title: tr("检查更新失败"), message: tr("GitHub Releases 返回了异常响应。")) }
                    return
                }
                do {
                    let infoJson = try updateInfoJson(
                        releaseJson: releaseJson,
                        currentVersion: coreVersion(),
                        platform: "macos"
                    )
                    guard let infoData = infoJson.data(using: .utf8),
                          let info = try? makeJSONDecoder().decode(UpdateInfo.self, from: infoData) else {
                        throw NSError(domain: "LiteMD", code: 2, userInfo: [NSLocalizedDescriptionKey: tr("更新数据解析失败")])
                    }
                    UserDefaults.standard.set(Date().timeIntervalSince1970, forKey: Self.updateCheckKey)
                    if !info.hasUpdate {
                        if manual {
                            self.showInfoAlert(title: tr("检查更新"), message: tr("当前已是最新版本 LiteMD %@。", info.currentVersion))
                        }
                        return
                    }
                    self.availableUpdate = info
                    self.updateDownloadProgress = nil
                    self.updatePresented = true
                } catch {
                    if manual { self.showInfoAlert(title: tr("检查更新失败"), message: error.localizedDescription) }
                }
            }
        }.resume()
    }

    func closeUpdateSheet() {
        guard !updateDownloading else { return }
        updatePresented = false
    }

    func openReleasePage(_ info: UpdateInfo) {
        guard let url = URL(string: info.releaseUrl) else { return }
        NSWorkspace.shared.open(url)
        updatePresented = false
    }

    func downloadAndOpenUpdate(_ info: UpdateInfo) {
        guard !updateDownloading,
              let downloadUrl = info.downloadUrl,
              let url = URL(string: downloadUrl) else { return }
        let assetName = info.assetName?.isEmpty == false ? info.assetName! : url.lastPathComponent
        let name = assetName.isEmpty ? "LiteMD-update" : assetName
        let destination = FileManager.default.temporaryDirectory
            .appendingPathComponent("LiteMD-update-\(UUID().uuidString)", isDirectory: true)
            .appendingPathComponent(name)
        try? FileManager.default.createDirectory(
            at: destination.deletingLastPathComponent(),
            withIntermediateDirectories: true
        )
        let handle = updateDownloadStart(
            url: downloadUrl,
            destination: destination.path,
            expectedSha256: info.assetSha256,
            expectedSize: info.assetSize,
            resume: true
        )
        updateDownloadHandle = handle
        updateDownloading = true
        updateDownloadProgress = nil
        updatePollTask?.cancel()
        updatePollTask = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                guard let self else { return }
                let status = (try? handle.statusJson()).flatMap { self.decode(UpdateDownloadStatus.self, from: $0) }
                if let status {
                    if let total = status.total, total > 0 {
                        self.updateDownloadProgress = min(1.0, max(0.0, Double(status.downloaded) / Double(total)))
                    } else if status.state == "verifying" {
                        self.updateDownloadProgress = 1.0
                    }
                    switch status.state {
                    case "completed":
                        self.finishUpdateDownload(.success(URL(fileURLWithPath: status.destination)))
                        return
                    case "failed", "cancelled":
                        let message = status.error ?? tr("下载安装包失败。")
                        self.finishUpdateDownload(.failure(NSError(
                            domain: "LiteMD",
                            code: 3,
                            userInfo: [NSLocalizedDescriptionKey: message]
                        )))
                        return
                    default:
                        break
                    }
                }
                if handle.isDone() {
                    let finalJson = (try? handle.statusJson()) ?? ""
                    let finalStatus = self.decode(UpdateDownloadStatus.self, from: finalJson)
                    if finalStatus?.state == "completed" {
                        self.finishUpdateDownload(.success(URL(fileURLWithPath: finalStatus?.destination ?? destination.path)))
                    } else {
                        self.finishUpdateDownload(.failure(NSError(
                            domain: "LiteMD",
                            code: 4,
                            userInfo: [NSLocalizedDescriptionKey: finalStatus?.error ?? tr("下载安装包失败。")]
                        )))
                    }
                    return
                }
                try? await Task.sleep(nanoseconds: 100_000_000)
            }
        }
    }

    private func finishUpdateDownload(_ result: Result<URL, Error>) {
        updatePollTask = nil
        updateDownloadHandle = nil
        updateDownloading = false
        switch result {
        case .success(let file):
            updateDownloadProgress = 1.0
            updatePresented = false
            showToast(tr("更新已下载，正在打开安装程序"))
            NSWorkspace.shared.open(file)
        case .failure(let error):
            updateDownloadProgress = nil
            showInfoAlert(title: tr("更新下载失败"), message: error.localizedDescription)
        }
    }

    private func showInfoAlert(title: String, message: String) {
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = message
        alert.addButton(withTitle: tr("好"))
        alert.runModal()
    }

    // MARK: - Persistence

    private func decode<T: Decodable>(_ type: T.Type, from json: String) -> T? {
        guard let data = json.data(using: .utf8) else { return nil }
        return try? makeJSONDecoder().decode(type, from: data)
    }

    private func encode<T: Encodable>(_ value: T) -> String? {
        guard let data = try? makeJSONEncoder().encode(value) else { return nil }
        return String(data: data, encoding: .utf8)
    }

    private func loadAll() {
        if let json = try? storagePreferencesJson(root: rootPath),
           let value = decode(Preferences.self, from: json) {
            prefs = value
        }
        AppLanguage.code = prefs.language.rawValue
        loadRecent()
        loadProgress()
        loadBookmarks()
    }

    private func loadRecent() {
        if let json = try? storageRecentFilesJson(root: rootPath),
           let value = decode(RecentFiles.self, from: json) {
            recentEntries = value.entries
        }
    }

    private func loadProgress() {
        if let json = try? storageReadingProgressJson(root: rootPath),
           let value = decode(ReadingProgressList.self, from: json) {
            progressEntries = value.entries
        }
    }

    private func loadBookmarks() {
        if let json = try? storageBookmarksJson(root: rootPath),
           let value = decode(Bookmarks.self, from: json) {
            bookmarks = value.items
        }
    }

    private func savePrefs() {
        do {
            guard let json = encode(prefs) else { return }
            try storageSavePreferencesJson(root: rootPath, preferencesJson: json)
        } catch {
            showToast(tr("设置保存失败：%@", "\(error)"))
        }
    }

    func updatePrefs(_ mutate: (inout Preferences) -> Void) {
        var copy = prefs
        mutate(&copy)
        guard copy != prefs else { return }
        AppLanguage.code = copy.language.rawValue
        prefs = copy
        savePrefs()
    }

    func toggleTheme() {
        switch prefs.theme {
        case .light:
            updatePrefs { $0.theme = .dark }
        case .dark:
            updatePrefs { $0.theme = .light }
        case .system:
            let isDark = NSApp.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
            updatePrefs { $0.theme = isDark ? .light : .dark }
        }
    }

    // MARK: - Document

    func openPanel() {
        let panel = NSOpenPanel()
        let types: [UTType?] = [
            UTType(filenameExtension: "md"),
            UTType(filenameExtension: "markdown"),
            UTType(filenameExtension: "txt"),
            UTType.plainText,
        ]
        panel.allowedContentTypes = types.compactMap { $0 }
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = false
        panel.canChooseFiles = true
        panel.prompt = tr("打开")
        NSApp.activate(ignoringOtherApps: true)
        let handleResult: (NSApplication.ModalResponse) -> Void = { [weak self] response in
            guard response == .OK, let url = panel.url else { return }
            DispatchQueue.main.async {
                self?.open(url: url)
            }
        }
        if let window = NSApp.keyWindow ?? NSApp.mainWindow {
            panel.beginSheetModal(for: window, completionHandler: handleResult)
        } else {
            panel.begin(completionHandler: handleResult)
        }
    }

    func openRecent(_ entry: RecentFile) {
        guard FileManager.default.fileExists(atPath: entry.path) else {
            showToast(tr("文件已不存在"))
            return
        }
        open(url: URL(fileURLWithPath: entry.path))
    }

    func open(url: URL) {
        let normalized = url.standardizedFileURL
        guard normalized.isFileURL else {
            showToast(tr("仅支持本地文件"))
            return
        }
        do {
            let path = normalized.path
            var modified = nowMillis()
            if let values = try? normalized.resourceValues(forKeys: [.contentModificationDateKey]),
               let date = values.contentModificationDate {
                modified = UInt64(max(0, date.timeIntervalSince1970 * 1000.0))
            }
            // macOS 阅读页按块数建立滚动列表，必须使用完整索引后再展示，
            // 否则大文件首次打开只能看到 64KiB 预览内容。
            let handle = try documentOpen(documentId: path, path: path)
            let decoded = RenderDocument(
                id: path,
                blocks: LazyBlocks(handle: handle),
                outline: LazyOutline(handle: handle)
            )
            let metaJson = try handle.metaJson(
                path: normalized.lastPathComponent,
                modifiedAt: modified
            )
            guard let decodedMeta = decode(DocumentMeta.self, from: metaJson) else {
                showToast(tr("文档元数据解析失败"))
                return
            }
            flushProgress()
            documentHandle = handle
            document = decoded
            documentCharacterCount = Int(handle.wordCount())
            meta = decodedMeta
            currentURL = normalized
            visibleBlockIndex = 0
            lastLiveBlockIndex = -1
            cancelSearch()
            searchVisible = false
            searchQuery = ""
            searchMatches = []
            currentMatchIndex = 0

            let entry = progressEntries.first(where: { $0.documentId == decodedMeta.id })
            if let entry {
                let sameHash = entry.fileHash == decodedMeta.contentHash
                let anchor = sameHash ? entry.anchor : nil
                restoreRequest = RestoreRequest(anchor: anchor, percent: entry.progressPercent)
                lastSavedPercent = entry.progressPercent
                lastSavedAnchor = anchor
                readingPosition.percent = entry.progressPercent
                readingPosition.anchor = anchor
            } else {
                restoreRequest = nil
                lastSavedPercent = 0
                lastSavedAnchor = nil
                readingPosition.percent = 0
                readingPosition.anchor = nil
            }

            _ = try storageRecordRecent(
                root: rootPath,
                documentId: decodedMeta.id,
                path: path,
                title: decodedMeta.title,
                now: nowMillis()
            )
            loadRecent()
        } catch {
            showToast(tr("打开失败：%@", "\(error)"))
        }
    }

    private func readSource(_ url: URL) -> String? {
        if let text = try? String(contentsOf: url, encoding: .utf8) {
            return text
        }
        var encoding: String.Encoding = .utf8
        if let text = try? String(contentsOf: url, usedEncoding: &encoding) {
            return text
        }
        return nil
    }

    func recentPercent(for entry: RecentFile) -> Double {
        progressEntries.first(where: { $0.documentId == entry.documentId })?.progressPercent ?? 0
    }

    func togglePin(_ entry: RecentFile) {
        do {
            _ = try storageToggleRecentPin(root: rootPath, documentId: entry.documentId)
            loadRecent()
        } catch {
            showToast(tr("置顶失败：%@", "\(error)"))
        }
    }

    func removeRecent(_ entry: RecentFile) {
        do {
            _ = try storageRemoveRecent(root: rootPath, documentId: entry.documentId)
            loadRecent()
        } catch {
            showToast(tr("移除失败：%@", "\(error)"))
        }
    }

    // MARK: - Progress

    func updateReadingAnchor(firstVisibleBlock: Int) {
        guard restoreRequest == nil else { return }
        updateReadingAnchorUnlocked(firstVisibleBlock: firstVisibleBlock)
    }

    func updateReadingPosition(firstVisibleBlock: Int, percent: Double) {
        guard restoreRequest == nil else { return }
        let clamped = min(100, max(0, percent))
        if readingPosition.percent != clamped {
            readingPosition.percent = clamped
        }
        updateReadingAnchorUnlocked(firstVisibleBlock: firstVisibleBlock)
    }

    private func updateReadingAnchorUnlocked(firstVisibleBlock: Int) {
        let index = max(0, firstVisibleBlock)
        visibleBlockIndex = index
        guard index != lastLiveBlockIndex else { return }
        lastLiveBlockIndex = index
        let nextAnchor = anchorAt(index: index)
        if readingPosition.anchor != nextAnchor {
            readingPosition.anchor = nextAnchor
        }
    }

    func recordProgress(firstVisibleBlock: Int, percent: Double) {
        visibleBlockIndex = firstVisibleBlock
        guard let meta else { return }
        // 流式打开时后台索引尚未生成文件 hash；此时写入会清掉已有进度校验信息。
        guard !meta.contentHash.isEmpty else { return }
        guard restoreRequest == nil else { return }
        let clamped = min(100, max(0, percent))
        let anchor = anchorAt(index: firstVisibleBlock)

        if lastSavedAnchor == anchor && abs(clamped - lastSavedPercent) < 0.5 {
            pendingProgress = nil
            progressSaveTask?.cancel()
            progressSaveTask = nil
            return
        }
        pendingProgress = ReadingProgress(
            documentId: meta.id,
            anchor: anchor,
            scrollTop: Double(firstVisibleBlock),
            progressPercent: clamped,
            fileHash: meta.contentHash,
            updatedAt: nowMillis()
        )
        progressSaveTask?.cancel()
        progressSaveTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 400_000_000)
            guard !Task.isCancelled else { return }
            self?.flushProgress()
        }
    }

    func flushProgress() {
        progressSaveTask?.cancel()
        progressSaveTask = nil
        guard let progress = pendingProgress, !progress.fileHash.isEmpty else {
            pendingProgress = nil
            return
        }
        pendingProgress = nil
        do {
            guard let json = encode(progress) else { return }
            let savedJson = try storageUpsertReadingProgressJson(root: rootPath, progressJson: json)
            lastSavedPercent = progress.progressPercent
            lastSavedAnchor = progress.anchor
            if let saved = decode(ReadingProgress.self, from: savedJson) {
                if let index = progressEntries.firstIndex(where: { $0.documentId == saved.documentId }) {
                    progressEntries[index] = saved
                } else {
                    progressEntries.append(saved)
                }
            }
        } catch {
            let message = "\(error)"
            if lastProgressError != message {
                lastProgressError = message
                showToast(tr("进度保存失败：%@", message))
            }
        }
    }

    func anchorAt(index: Int) -> String? {
        sectionForBlock(index: index)?.anchor
    }

    func blockIndex(forAnchor anchor: String) -> Int? {
        guard let handle = documentHandle,
              let json = try? handle.blockForAnchorJson(anchor: anchor) else { return nil }
        return decode(Int?.self, from: json) ?? nil
    }

    func approximateIndex(forPercent percent: Double) -> Int {
        let count = Int(documentHandle?.blockCount() ?? 0)
        guard count > 0 else { return 0 }
        let ratio = min(100, max(0, percent)) / 100.0
        return min(count - 1, max(0, Int(Double(count - 1) * ratio)))
    }

    func requestJump(blockIndex: Int, anchor: JumpAnchor = .top) {
        let count = Int(documentHandle?.blockCount() ?? 0)
        guard count > 0 else { return }
        let index = min(max(blockIndex, 0), count - 1)
        scrollTarget = ScrollTarget(blockIndex: index, anchor: anchor)
    }

    func requestJump(percent: Double) {
        requestJump(blockIndex: approximateIndex(forPercent: percent))
    }

    func consumeRestoreRequest() -> RestoreRequest? {
        let value = restoreRequest
        restoreRequest = nil
        return value
    }

    func consumeScrollTarget() -> ScrollTarget? {
        let value = scrollTarget
        scrollTarget = nil
        return value
    }

    // MARK: - Bookmarks

    func bookmarksForCurrentDocument() -> [Bookmark] {
        guard let id = meta?.id else { return [] }
        return bookmarks
            .filter { $0.documentId == id }
            .sorted { lhs, rhs in
                if lhs.progressPercent != rhs.progressPercent {
                    return lhs.progressPercent < rhs.progressPercent
                }
                return lhs.createdAt < rhs.createdAt
            }
    }

    func addBookmark() {
        let count = Int(documentHandle?.blockCount() ?? 0)
        guard let meta, count > 0 else {
            showToast(tr("请先打开文档"))
            return
        }
        let index = min(max(visibleBlockIndex, 0), count - 1)
        let block = document?.blocks[index] ?? .paragraph(inlines: [])
        let text = block.plainText().replacingOccurrences(of: "\n", with: " ").trimmingCharacters(in: .whitespacesAndNewlines)
        let title = text.isEmpty ? tr("第 %d 段", index + 1) : String(text.prefix(60))
        let bookmark = Bookmark(
            id: "",
            documentId: meta.id,
            anchor: anchorAt(index: index),
            progressPercent: readingPosition.percent,
            title: title,
            createdAt: nowMillis()
        )
        do {
            guard let json = encode(bookmark) else { return }
            _ = try storageAddBookmarkJson(root: rootPath, bookmarkJson: json)
            loadBookmarks()
            showToast(tr("已添加书签"))
        } catch {
            showToast(tr("书签保存失败：%@", "\(error)"))
        }
    }

    private func sectionForBlock(index: Int) -> OutlineItem? {
        guard let handle = documentHandle else { return nil }
        let count = Int(handle.blockCount())
        guard count > 0 else { return nil }
        let safeIndex = min(max(index, 0), count - 1)
        guard let json = try? handle.sectionForBlockJson(blockIndex: UInt32(safeIndex)) else {
            return nil
        }
        return decode(OutlineItem?.self, from: json) ?? nil
    }

    func removeBookmark(_ bookmark: Bookmark) {
        do {
            _ = try storageRemoveBookmark(root: rootPath, bookmarkId: bookmark.id)
            loadBookmarks()
        } catch {
            showToast(tr("移除书签失败：%@", "\(error)"))
        }
    }

    func jumpToBookmark(_ bookmark: Bookmark) {
        if let anchor = bookmark.anchor, let index = blockIndex(forAnchor: anchor) {
            requestJump(blockIndex: index)
        } else {
            requestJump(percent: bookmark.progressPercent)
        }
    }

    // MARK: - Search

    func toggleSearch() {
        if searchVisible {
            closeSearch()
        } else {
            searchVisible = true
            if !searchQuery.isEmpty { performSearch() }
        }
    }

    func closeSearch() {
        cancelSearch()
        searchVisible = false
        searchMatches = []
        currentMatchIndex = 0
    }

    func setSearchQuery(_ query: String) {
        searchQuery = query
        cancelSearch()
        searchMatches = []
        currentMatchIndex = 0
        guard !query.isEmpty else { return }
        // 输入过程中每个按键都全量扫描大文档会明显卡顿，稍等用户停止输入后再搜索。
        searchDebounceTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 180_000_000)
            guard !Task.isCancelled, let self else { return }
            self.performSearch()
        }
    }

    private func performSearch() {
        searchDebounceTask = nil
        cancelSearch()
        guard !searchQuery.isEmpty, let handle = documentHandle else {
            searchMatches = []
            currentMatchIndex = 0
            return
        }
        let query = searchQuery
        let generation = searchGeneration
        searchMatches = []
        currentMatchIndex = 0
        let session: SearchHandle
        do {
            session = try documentSearchStart(handle: handle, query: query, caseSensitive: false)
        } catch {
            return
        }
        searchHandle = session
        searchTask = Task.detached(priority: .userInitiated) { [weak self] in
            var pending: [SearchMatch] = []
            var lastPublish = Date.distantPast
            do {
                while !Task.isCancelled {
                    let json = try session.nextBatchJson(maxResults: 256, timeoutMs: 40)
                    if json != "[]", !json.isEmpty {
                        let batch = (try? makeJSONDecoder().decode([SearchMatch].self, from: Data(json.utf8))) ?? []
                        if !batch.isEmpty {
                            pending.append(contentsOf: batch)
                        }
                    }
                    let done = session.isDone()
                    let now = Date()
                    if !pending.isEmpty,
                       pending.count >= 64 || done || now.timeIntervalSince(lastPublish) >= 0.08 {
                        let delta = pending
                        pending.removeAll(keepingCapacity: true)
                        lastPublish = now
                        await MainActor.run { [weak self] in
                            guard let self, self.searchGeneration == generation else { return }
                            let firstBatch = self.searchMatches.isEmpty
                            self.searchMatches.append(contentsOf: delta)
                            if firstBatch, let first = delta.first {
                                self.currentMatchIndex = 0
                                self.requestJump(blockIndex: first.blockIndex, anchor: .center)
                            }
                        }
                    }
                    if done && pending.isEmpty { break }
                }
            } catch {
                if !Task.isCancelled {
                    await MainActor.run { [weak self] in
                        guard let self, self.searchGeneration == generation else { return }
                        self.showToast(tr("搜索失败"))
                    }
                }
            }
            session.cancel()
        }
    }

    private func cancelSearch() {
        searchDebounceTask?.cancel()
        searchDebounceTask = nil
        searchGeneration += 1
        searchTask?.cancel()
        searchTask = nil
        searchHandle?.cancel()
        searchHandle = nil
    }

    func nextMatch() {
        guard !searchMatches.isEmpty else { return }
        currentMatchIndex = (currentMatchIndex + 1) % searchMatches.count
        requestJump(blockIndex: searchMatches[currentMatchIndex].blockIndex, anchor: .center)
    }

    func previousMatch() {
        guard !searchMatches.isEmpty else { return }
        let count = searchMatches.count
        currentMatchIndex = (currentMatchIndex - 1 + count) % count
        requestJump(blockIndex: searchMatches[currentMatchIndex].blockIndex, anchor: .center)
    }

    func jumpToSearchMatch(_ index: Int) {
        guard searchMatches.indices.contains(index) else { return }
        currentMatchIndex = index
        requestJump(blockIndex: searchMatches[index].blockIndex, anchor: .center)
    }

    // MARK: - Sidebar

    func showSidebar(_ tab: SidebarTab) {
        if !sidebarVisible {
            withAnimation(.easeInOut(duration: 0.18)) {
                sidebarVisible = true
            }
            UserDefaults.standard.set(false, forKey: Self.sidebarVisibleKey)
        }
        sidebarTab = tab
    }

    func toggleSidebar() {
        withAnimation(.easeInOut(duration: 0.18)) {
            sidebarVisible.toggle()
        }
        UserDefaults.standard.set(!sidebarVisible, forKey: Self.sidebarVisibleKey)
    }

    func jumpToOutline(_ item: OutlineItem) {
        guard let index = blockIndex(forAnchor: item.anchor) else { return }
        requestJump(blockIndex: index)
    }

    func jumpToAnchor(_ anchor: String) {
        let decoded = anchor.removingPercentEncoding ?? anchor
        guard let index = blockIndex(forAnchor: decoded) else {
            showToast(tr("找不到这个标题"))
            return
        }
        requestJump(blockIndex: index)
    }

    // MARK: - Toast

    func showToast(_ message: String) {
        toast = message
        let token = UUID()
        toastToken = token
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 2_400_000_000)
            if toastToken == token {
                toast = nil
            }
        }
    }
}
