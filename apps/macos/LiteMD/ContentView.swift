import SwiftUI
import UniformTypeIdentifiers
import Combine
import AppKit

struct ContentView: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let dark = model.prefs.theme.resolvedDark(system: colorScheme)
        let palette = LitePalette.make(dark: dark)
        ZStack(alignment: .top) {
            VStack(spacing: 0) {
                TopBar(palette: palette, dark: dark)
                Rectangle().fill(palette.lineSubtle).frame(height: 1)
                HStack(spacing: 0) {
                    SidebarView(palette: palette)
                        .environmentObject(model.readingPosition)
                        .frame(width: 272, alignment: .leading)
                        .frame(width: model.sidebarVisible ? 272 : 0, alignment: .leading)
                        .clipped()
                        .opacity(model.sidebarVisible ? 1 : 0)
                        .allowsHitTesting(model.sidebarVisible)
                        .accessibilityHidden(!model.sidebarVisible)
                    Rectangle()
                        .fill(palette.lineSubtle)
                        .frame(width: model.sidebarVisible ? 1 : 0)
                    ZStack(alignment: .top) {
                        if model.document != nil {
                            DocumentReaderView(palette: palette, dark: dark)
                                .background(palette.readingPaper)
                        } else {
                            EmptyReaderView(palette: palette)
                        }
                        if model.searchVisible {
                            SearchOverlay(palette: palette)
                        }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .contextMenu {
                        if model.currentURL != nil {
                            Button(tr("在访达中显示")) {
                                model.revealCurrentDocument()
                            }
                        }
                    }
                }
                .clipped()
                .animation(.easeInOut(duration: 0.18), value: model.sidebarVisible)
                StatusBar(palette: palette)
                    .environmentObject(model.readingPosition)
            }
            if let toast = model.toast {
                ToastView(message: toast, palette: palette)
                    .padding(.top, 56)
                    .transition(.opacity.combined(with: .move(edge: .top)))
            }
        }
        .background(palette.bg)
        .background(UpdateSheetHost().environmentObject(model))
        .preferredColorScheme(model.prefs.theme.colorScheme)
        .sheet(isPresented: $model.settingsPresented) {
            SettingsView()
                .environmentObject(model)
        }
        .onDrop(of: [UTType.fileURL], isTargeted: nil) { providers in
            handleDrop(providers)
        }
        .onOpenURL { url in
            model.open(url: url)
        }
        .environment(\.openURL, OpenURLAction { url in
            if url.scheme == "litemd-anchor" {
                let anchor = url.path.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
                model.jumpToAnchor(anchor)
                return .handled
            }
            return .systemAction
        })
        .onAppear {
            model.installFullScreenShortcut()
            model.maybeAutoCheckForUpdates()
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.willTerminateNotification)) { _ in
            model.flushProgress()
        }
        .frame(minWidth: 960, minHeight: 600)
    }

    private func handleDrop(_ providers: [NSItemProvider]) -> Bool {
        for provider in providers {
            if provider.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) {
                provider.loadItem(forTypeIdentifier: UTType.fileURL.identifier, options: nil) { item, _ in
                    var url: URL?
                    if let data = item as? Data {
                        url = URL(dataRepresentation: data, relativeTo: nil)
                    } else if let value = item as? URL {
                        url = value
                    } else if let value = item as? String {
                        url = URL(string: value)
                    }
                    if let url {
                        DispatchQueue.main.async {
                            model.open(url: url)
                        }
                    }
                }
                return true
            }
        }
        return false
    }
}

struct TopBar: View {
    @EnvironmentObject private var model: AppModel
    let palette: LitePalette
    let dark: Bool

    var body: some View {
        ZStack {
            Text(title)
                .font(LiteFonts.sans(12, weight: .medium))
                .foregroundColor(palette.muted)
                .lineLimit(1)
                .truncationMode(.middle)
                .padding(.horizontal, 170)
            HStack(spacing: 0) {
                IconButton(
                    systemName: "sidebar.left",
                    active: model.sidebarVisible,
                    palette: palette,
                    help: tr("显示或隐藏目录")
                ) {
                    model.toggleSidebar()
                }
                .padding(.leading, 14)
                Spacer()
                HStack(spacing: 6) {
                    IconButton(systemName: "magnifyingglass", active: model.searchVisible, palette: palette, help: tr("文内搜索 (⌘F)")) {
                        model.toggleSearch()
                    }
                    IconButton(systemName: "bookmark", active: false, palette: palette, help: tr("添加书签 (⌘D)")) {
                        model.addBookmark()
                    }
                    IconButton(
                        systemName: dark ? "moon" : "sun.max",
                        active: false,
                        palette: palette,
                        help: tr("切换主题")
                    ) {
                        model.toggleTheme()
                    }
                    IconButton(systemName: "gearshape", active: model.settingsPresented, palette: palette, help: tr("设置 (⌘,)")) {
                        model.settingsPresented = true
                    }
                }
                .padding(.trailing, 14)
            }
        }
        .frame(height: 44)
        .background(palette.bg)
        .contextMenu {
            if model.currentURL != nil {
                Button(tr("在访达中显示")) {
                    model.revealCurrentDocument()
                }
            }
        }
    }

    private var title: String {
        if let meta = model.meta {
            return "\(meta.title) — LiteMD"
        }
        return "LiteMD"
    }
}

struct IconButton: View {
    let systemName: String
    let active: Bool
    let palette: LitePalette
    let help: String
    let action: () -> Void
    @StateObject private var hovering = LocalState(false)

    var body: some View {
        Button(action: action) {
            Image(systemName: systemName)
                .font(.system(size: 13, weight: .medium))
                .foregroundColor(active ? palette.primaryStrong : palette.muted)
                .frame(width: 32, height: 32)
                .background(active ? palette.primarySoft : (hovering.value ? palette.surface2 : Color.clear))
                .clipShape(RoundedRectangle(cornerRadius: 6))
                .contentShape(Rectangle())
        }
        .buttonStyle(LitePressStyle())
        .help(help)
        .onHover { hovering.value = $0 }
        .animation(.easeOut(duration: 0.12), value: hovering.value)
    }
}

struct SidebarTabButton: View {
    let label: String
    let active: Bool
    let palette: LitePalette
    let action: () -> Void
    @StateObject private var hovering = LocalState(false)

    var body: some View {
        Button(action: action) {
            Text(label)
                .font(LiteFonts.sans(11.5, weight: .medium))
                .foregroundColor(active ? palette.primaryStrong : palette.muted)
                .frame(maxWidth: .infinity)
                .frame(height: 32)
                .background(active ? palette.primarySoft : (hovering.value ? palette.surface.opacity(0.55) : Color.clear))
                .clipShape(RoundedRectangle(cornerRadius: 6))
                .contentShape(Rectangle())
        }
        .buttonStyle(LitePressStyle())
        .onHover { hovering.value = $0 }
        .animation(.easeOut(duration: 0.12), value: hovering.value)
    }
}

struct SidebarView: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var position: ReadingPosition
    let palette: LitePalette
    @StateObject private var openHovering = LocalState(false)

    var body: some View {
        ScrollViewReader { proxy in
            VStack(alignment: .leading, spacing: 0) {
                documentHeader
                    .contextMenu {
                        if model.currentURL != nil {
                            Button(tr("在访达中显示")) {
                                model.revealCurrentDocument()
                            }
                        }
                    }
                sidebarTabs
                    .padding(.horizontal, 16)
                    .padding(.bottom, 12)
                Rectangle().fill(palette.lineSubtle).frame(height: 1)
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 2) {
                        switch model.sidebarTab {
                        case .toc:
                            tocList
                        case .bookmarks:
                            bookmarksList
                        case .recent:
                            recentList
                        }
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(maxHeight: .infinity)
                Rectangle().fill(palette.lineSubtle).frame(height: 1)
                sidebarFooter
            }
            .background(palette.bg)
            .onChange(of: position.anchor) { anchor in
                scrollToActive(anchor, proxy: proxy, animated: true)
            }
            .onChange(of: model.sidebarTab) { _ in
                scrollToActive(position.anchor, proxy: proxy, animated: false)
            }
        }
    }

    private func scrollToActive(_ anchor: String?, proxy: ScrollViewProxy, animated: Bool) {
        guard model.sidebarTab == .toc, let anchor else { return }
        if animated {
            withAnimation(.easeInOut(duration: 0.18)) {
                proxy.scrollTo(anchor, anchor: .center)
            }
        } else {
            DispatchQueue.main.async {
                proxy.scrollTo(anchor, anchor: .center)
            }
        }
    }

    private var documentHeader: some View {
        VStack(alignment: .leading, spacing: 7) {
            Text(tr("正在阅读"))
                .font(LiteFonts.sans(10.5, weight: .medium))
                .foregroundColor(palette.muted)
                .tracking(1.0)
            if let meta = model.meta {
                Text(meta.title)
                    .font(LiteFonts.serif(16, weight: .semibold))
                    .foregroundColor(palette.text)
                    .lineLimit(2)
                HStack(spacing: 6) {
                    Image(systemName: "doc.text")
                    Text("\(meta.path) · \(formatByteCount(meta.size))")
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                .font(LiteFonts.sans(10.5))
                .foregroundColor(palette.muted)
            } else {
                Text(tr("尚未打开文档"))
                    .font(LiteFonts.serif(15, weight: .semibold))
                    .foregroundColor(palette.text)
                Text(tr("打开一份 Markdown 文件开始阅读"))
                    .font(LiteFonts.sans(11))
                    .foregroundColor(palette.muted)
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 18)
        .padding(.bottom, 16)
    }

    private var sidebarTabs: some View {
        HStack(spacing: 2) {
            ForEach(SidebarTab.allCases, id: \.rawValue) { tab in
                SidebarTabButton(
                    label: tab.label,
                    active: model.sidebarTab == tab,
                    palette: palette
                ) {
                    model.sidebarTab = tab
                }
            }
        }
        .padding(2)
        .background(palette.surface2)
        .clipShape(RoundedRectangle(cornerRadius: 8))
    }

    private var outlineItems: LazyOutline {
        model.document?.outline ?? .empty
    }

    private var tocList: some View {
        let items = outlineItems
        return Group {
            if items.isEmpty {
                emptyHint(tr("打开文档后，章节会显示在这里"))
            } else {
                ForEach(items.indices, id: \.self) { index in
                    let item = items[index]
                    OutlineRow(item: item, index: index, palette: palette, active: position.anchor == item.anchor) {
                        model.jumpToOutline(item)
                    }
                    .id(item.anchor)
                }
            }
        }
    }

    private var bookmarksList: some View {
        let items = model.bookmarksForCurrentDocument()
        return Group {
            if items.isEmpty {
                emptyHint(tr("还没有书签\n点击顶部书签图标，把当前位置记下来"))
            } else {
                ForEach(items) { bookmark in
                    BookmarkRow(bookmark: bookmark, palette: palette)
                }
            }
        }
    }

    private var recentList: some View {
        let pinned = model.recentEntries.filter { $0.pinned }
        let others = model.recentEntries.filter { !$0.pinned }
        return Group {
            if model.recentEntries.isEmpty {
                emptyHint(tr("还没有最近打开的文件"))
            } else {
                if !pinned.isEmpty {
                    sectionTitle(tr("已置顶"))
                    ForEach(pinned) { entry in recentRow(entry) }
                }
                if !others.isEmpty {
                    if !pinned.isEmpty { sectionTitle(tr("最近打开")).padding(.top, 6) }
                    ForEach(others) { entry in recentRow(entry) }
                }
            }
        }
    }

    private func recentRow(_ entry: RecentFile) -> some View {
        RecentRow(entry: entry, palette: palette)
    }

    private func sectionTitle(_ text: String) -> some View {
        Text(text)
            .font(LiteFonts.sans(10, weight: .medium))
            .foregroundColor(palette.muted)
            .tracking(0.8)
            .padding(.horizontal, 4)
            .padding(.bottom, 4)
    }

    private func emptyHint(_ text: String) -> some View {
        Text(text)
            .font(LiteFonts.sans(11.5))
            .foregroundColor(palette.muted)
            .lineSpacing(4)
            .padding(.horizontal, 4)
            .padding(.top, 8)
    }

    private var sidebarFooter: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(tr("阅读进度"))
                    .font(LiteFonts.sans(10.5))
                    .foregroundColor(palette.muted)
                Spacer()
                Text("\(Int(position.percent.rounded()))%")
                    .font(LiteFonts.mono(10.5))
                    .foregroundColor(palette.primaryStrong)
            }
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    Capsule().fill(palette.surface2)
                    Capsule()
                        .fill(palette.primary)
                        .frame(width: max(0, geo.size.width * CGFloat(position.percent) / 100))
                }
            }
            .frame(height: 3)
            Button {
                model.openPanel()
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "folder")
                    Text(tr("打开文件"))
                }
                .font(LiteFonts.sans(11.5, weight: .medium))
                .foregroundColor(palette.text)
                .frame(maxWidth: .infinity)
                .frame(height: 34)
                .background(openHovering.value ? palette.surface2 : palette.surface)
                .overlay(
                    RoundedRectangle(cornerRadius: 6)
                        .stroke(palette.line, lineWidth: 1)
                )
                .clipShape(RoundedRectangle(cornerRadius: 6))
                .contentShape(Rectangle())
            }
            .buttonStyle(LitePressStyle())
            .onHover { openHovering.value = $0 }
            .animation(.easeOut(duration: 0.12), value: openHovering.value)
        }
        .padding(16)
    }
}

struct BookmarkRow: View {
    @EnvironmentObject private var model: AppModel
    let bookmark: Bookmark
    let palette: LitePalette
    @StateObject private var hovering = LocalState(false)

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            Button {
                model.jumpToBookmark(bookmark)
            } label: {
                VStack(alignment: .leading, spacing: 6) {
                    Text(bookmark.title)
                        .font(LiteFonts.serif(13))
                        .foregroundColor(palette.text)
                        .lineLimit(2)
                        .multilineTextAlignment(.leading)
                    HStack(spacing: 6) {
                        Text("\(Int(bookmark.progressPercent.rounded()))%")
                            .font(LiteFonts.mono(10.5))
                            .foregroundColor(palette.primaryStrong)
                        Text("·")
                            .foregroundColor(palette.muted)
                        Text(formatRelativeTime(bookmark.createdAt))
                            .font(LiteFonts.sans(10.5))
                            .foregroundColor(palette.muted)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(LitePressStyle())
            IconButton(systemName: "trash", active: false, palette: palette, help: tr("删除书签")) {
                model.removeBookmark(bookmark)
            }
        }
        .padding(12)
        .background(hovering.value ? palette.surface2.opacity(0.55) : palette.surface)
        .clipShape(RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).stroke(palette.lineSubtle, lineWidth: 1))
        .padding(.bottom, 8)
        .onHover { hovering.value = $0 }
        .animation(.easeOut(duration: 0.12), value: hovering.value)
    }
}

struct RecentRow: View {
    @EnvironmentObject private var model: AppModel
    let entry: RecentFile
    let palette: LitePalette
    @StateObject private var hovering = LocalState(false)

    var body: some View {
        let percent = model.recentPercent(for: entry)
        let isCurrent = entry.documentId == model.meta?.id
        HStack(alignment: .top, spacing: 4) {
            Button {
                model.openRecent(entry)
            } label: {
                VStack(alignment: .leading, spacing: 4) {
                    Text(entry.title)
                        .font(LiteFonts.serif(13, weight: .semibold))
                        .foregroundColor(palette.text)
                        .lineLimit(1)
                    Text(entry.path)
                        .font(LiteFonts.mono(10))
                        .foregroundColor(palette.muted)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    HStack(spacing: 6) {
                        GeometryReader { geo in
                            ZStack(alignment: .leading) {
                                Capsule().fill(palette.surface2)
                                Capsule().fill(palette.primary)
                                    .frame(width: max(0, geo.size.width * CGFloat(percent) / 100))
                            }
                        }
                        .frame(width: 52, height: 3)
                        Text("\(Int(percent.rounded()))%")
                            .font(LiteFonts.mono(10))
                            .foregroundColor(palette.muted)
                        Spacer()
                        Text(formatRelativeTime(entry.lastOpenedAt))
                            .font(LiteFonts.sans(10))
                            .foregroundColor(palette.muted)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(LitePressStyle())
            .contextMenu {
                Button {
                    model.revealInFinder(entry.path)
                } label: {
                    Text(tr("在访达中显示"))
                }
                Button {
                    model.togglePin(entry)
                } label: {
                    Text(entry.pinned ? tr("取消置顶") : tr("置顶"))
                }
                Button {
                    model.removeRecent(entry)
                } label: {
                    Text(tr("从最近记录中移除"))
                }
            }
            IconButton(
                systemName: entry.pinned ? "pin.fill" : "pin",
                active: entry.pinned,
                palette: palette,
                help: entry.pinned ? tr("取消置顶") : tr("置顶")
            ) {
                model.togglePin(entry)
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 9)
        .background(isCurrent ? palette.primarySoft : (hovering.value ? palette.surface2.opacity(0.55) : Color.clear))
        .clipShape(RoundedRectangle(cornerRadius: 8))
        .padding(.bottom, 4)
        .onHover { hovering.value = $0 }
        .animation(.easeOut(duration: 0.12), value: hovering.value)
    }
}

struct OutlineRow: View {
    let item: OutlineItem
    let index: Int
    let palette: LitePalette
    let active: Bool
    let action: () -> Void
    @StateObject private var hovering = LocalState(false)

    var body: some View {
        Button(action: action) {
            HStack(alignment: .top, spacing: 10) {
                if item.level <= 2 {
                    Text(String(format: "%02d", index + 1))
                        .font(LiteFonts.mono(10))
                        .foregroundColor(palette.accent)
                        .frame(width: 20, alignment: .leading)
                        .padding(.top, 2)
                } else {
                    Spacer().frame(width: 20)
                }
                Text(item.title)
                    .font(LiteFonts.sans(item.level <= 2 ? 12.5 : 11.5, weight: item.level <= 2 ? .medium : .regular))
                    .foregroundColor(active ? palette.primaryStrong : palette.text)
                    .lineLimit(2)
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 7)
            .background(active ? palette.primarySoft : (hovering.value ? palette.surface2.opacity(0.6) : Color.clear))
            .clipShape(RoundedRectangle(cornerRadius: 6))
            .contentShape(Rectangle())
        }
        .buttonStyle(LitePressStyle())
        .onHover { hovering.value = $0 }
        .animation(.easeOut(duration: 0.12), value: hovering.value)
    }
}

struct EmptyReaderView: View {
    @EnvironmentObject private var model: AppModel
    let palette: LitePalette

    var body: some View {
        VStack(spacing: 16) {
            Spacer()
            Image(systemName: "book.closed")
                .font(.system(size: 40, weight: .light))
                .foregroundColor(palette.primary)
            Text("LiteMD")
                .font(LiteFonts.serif(38, weight: .semibold))
                .foregroundColor(palette.text)
            Text(tr("简单阅读，专注当下。\n打开一份 Markdown 文档，开始轻松的阅读。"))
                .font(LiteFonts.sans(13))
                .foregroundColor(palette.muted)
                .multilineTextAlignment(.center)
                .lineSpacing(5)
            HStack(spacing: 10) {
                Button {
                    model.openPanel()
                } label: {
                    Label(tr("打开文件…"), systemImage: "folder")
                        .font(LiteFonts.sans(12.5, weight: .medium))
                        .foregroundColor(palette.primaryInk)
                        .padding(.horizontal, 16)
                        .frame(height: 34)
                        .background(palette.primary)
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                }
                .buttonStyle(.plain)
                if let last = model.recentEntries.first {
                    Button {
                        model.openRecent(last)
                    } label: {
                        Text(tr("继续阅读：%@", last.title))
                            .font(LiteFonts.sans(12.5, weight: .medium))
                            .foregroundColor(palette.text)
                            .padding(.horizontal, 14)
                            .frame(height: 34)
                            .background(palette.surface)
                            .overlay(RoundedRectangle(cornerRadius: 6).stroke(palette.line, lineWidth: 1))
                            .clipShape(RoundedRectangle(cornerRadius: 6))
                    }
                    .buttonStyle(.plain)
                }
            }
            Text(tr("也可以把 .md 文件拖进窗口"))
                .font(LiteFonts.sans(11))
                .foregroundColor(palette.muted)
            Spacer()
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(palette.readingPaper)
    }
}

struct SearchOverlay: View {
    @EnvironmentObject private var model: AppModel
    let palette: LitePalette
    @FocusState private var focused: Bool

    var body: some View {
        let count = model.searchMatches.count
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 9) {
                Image(systemName: "magnifyingglass")
                    .font(.system(size: 13))
                    .foregroundColor(palette.muted)
                TextField(tr("在文档中搜索"), text: Binding(
                    get: { model.searchQuery },
                    set: { model.setSearchQuery($0) }
                ))
                .textFieldStyle(.plain)
                .font(LiteFonts.sans(14))
                .foregroundColor(palette.text)
                .focused($focused)
                if count > 0 {
                    Text("\(model.currentMatchIndex + 1) / \(count)")
                        .font(LiteFonts.mono(11))
                        .foregroundColor(palette.muted)
                }
                Button {
                    model.previousMatch()
                } label: {
                    Image(systemName: "chevron.up")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundColor(count > 0 ? palette.text : palette.muted.opacity(0.4))
                        .frame(width: 24, height: 24)
                }
                .buttonStyle(.plain)
                .disabled(count == 0)
                Button {
                    model.nextMatch()
                } label: {
                    Image(systemName: "chevron.down")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundColor(count > 0 ? palette.text : palette.muted.opacity(0.4))
                        .frame(width: 24, height: 24)
                }
                .buttonStyle(.plain)
                .disabled(count == 0)
                Button {
                    model.closeSearch()
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundColor(palette.muted)
                        .frame(width: 24, height: 24)
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, 14)
            .frame(height: 38)
            .background(palette.surface)
            .overlay(
                RoundedRectangle(cornerRadius: 6)
                    .stroke(palette.primary, lineWidth: 1)
            )
            .clipShape(RoundedRectangle(cornerRadius: 6))

            if !model.searchMatches.isEmpty {
                ScrollViewReader { proxy in
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 0) {
                            ForEach(model.searchMatches.indices, id: \.self) { index in
                                searchRow(index: index, match: model.searchMatches[index])
                                    .id(index)
                            }
                        }
                        .padding(6)
                    }
                    .frame(maxHeight: 280)
                    .onChange(of: model.currentMatchIndex) { index in
                        withAnimation(.easeInOut(duration: 0.12)) {
                            proxy.scrollTo(index, anchor: .center)
                        }
                    }
                }
            } else if !model.searchQuery.isEmpty {
                Text(tr("没有找到匹配内容"))
                    .font(LiteFonts.sans(12))
                    .foregroundColor(palette.muted)
                    .padding(14)
            }
        }
        .frame(maxWidth: 800)
        .background(palette.surface)
        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 10)
                .stroke(palette.lineSubtle, lineWidth: 1)
        )
        .shadow(color: Color.black.opacity(0.18), radius: 18, x: 0, y: 8)
        .padding(.top, 10)
        .onAppear { focused = true }
        .onExitCommand { model.closeSearch() }
        .background(SearchMonitor(
            onUp: { model.previousMatch() },
            onDown: { model.nextMatch() },
            onOutsideClick: { model.closeSearch() }
        ))
    }

    private func searchRow(index: Int, match: SearchMatch) -> some View {
        let blocks = model.document?.blocks
        let block = blocks.flatMap { match.blockIndex >= 0 && match.blockIndex < $0.count ? $0[match.blockIndex] : nil }
        let text = block?.plainText() ?? ""
        let byteCount = text.utf8.count
        let start = max(0, match.start - 20)
        let end = min(byteCount, match.end + 36)
        let snippet = utf8Slice(text, start: start, end: end)
            .replacingOccurrences(of: "\n", with: " ")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let isCurrent = index == model.currentMatchIndex
        return Button {
            model.jumpToSearchMatch(index)
        } label: {
            HStack(alignment: .top, spacing: 12) {
                Text(String(format: "%02d", match.blockIndex + 1))
                    .font(LiteFonts.mono(10))
                    .foregroundColor(palette.accent)
                    .padding(.top, 2)
                VStack(alignment: .leading, spacing: 3) {
                    Text(tr("第 %d 段", match.blockIndex + 1))
                        .font(LiteFonts.sans(10.5))
                        .foregroundColor(isCurrent ? palette.primaryStrong : palette.muted)
                    Text(snippet.isEmpty ? AttributedString("…") : highlightedSnippet("…\(snippet)…"))
                        .font(LiteFonts.serif(12.5))
                        .foregroundColor(palette.text)
                        .lineLimit(2)
                        .multilineTextAlignment(.leading)
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 9)
            .background(isCurrent ? palette.primarySoft : Color.clear)
            .clipShape(RoundedRectangle(cornerRadius: 6))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func highlightedSnippet(_ text: String) -> AttributedString {
        let query = model.searchQuery
        guard !query.isEmpty else { return AttributedString(text) }
        var result = AttributedString()
        var searchStart = text.startIndex
        while let range = text.range(
            of: query,
            options: [.caseInsensitive],
            range: searchStart..<text.endIndex
        ) {
            if searchStart < range.lowerBound {
                result.append(AttributedString(String(text[searchStart..<range.lowerBound])))
            }
            var piece = AttributedString(String(text[range]))
            piece.backgroundColor = Color(hex: 0xFFD54F).opacity(0.45)
            result.append(piece)
            searchStart = range.upperBound
        }
        if searchStart < text.endIndex {
            result.append(AttributedString(String(text[searchStart...])))
        }
        return result
    }
}

private final class SearchMonitorView: NSView {
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

private struct SearchMonitor: NSViewRepresentable {
    let onUp: () -> Void
    let onDown: () -> Void
    let onOutsideClick: () -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(onUp: onUp, onDown: onDown, onOutsideClick: onOutsideClick)
    }

    func makeNSView(context: Context) -> SearchMonitorView {
        let view = SearchMonitorView()
        context.coordinator.view = view
        context.coordinator.install()
        return view
    }

    func updateNSView(_ nsView: SearchMonitorView, context: Context) {
        context.coordinator.onUp = onUp
        context.coordinator.onDown = onDown
        context.coordinator.onOutsideClick = onOutsideClick
    }

    static func dismantleNSView(_ nsView: SearchMonitorView, coordinator: Coordinator) {
        coordinator.uninstall()
    }

    final class Coordinator {
        var onUp: () -> Void
        var onDown: () -> Void
        var onOutsideClick: () -> Void
        weak var view: SearchMonitorView?
        private var keyMonitor: Any?
        private var mouseMonitor: Any?

        init(
            onUp: @escaping () -> Void,
            onDown: @escaping () -> Void,
            onOutsideClick: @escaping () -> Void
        ) {
            self.onUp = onUp
            self.onDown = onDown
            self.onOutsideClick = onOutsideClick
        }

        func install() {
            let blockedModifiers: NSEvent.ModifierFlags = [.command, .option, .control]
            keyMonitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown]) { [weak self] event in
                guard let self, let view = self.view, view.window != nil else { return event }
                guard event.modifierFlags.intersection(blockedModifiers).isEmpty else { return event }
                switch event.keyCode {
                case 126:
                    self.onUp()
                    return nil
                case 125:
                    self.onDown()
                    return nil
                default:
                    return event
                }
            }
            mouseMonitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown]) { [weak self] event in
                guard let self,
                      let view = self.view,
                      let window = view.window,
                      event.window === window else { return event }
                let point = view.convert(event.locationInWindow, from: nil)
                if view.bounds.contains(point) { return event }
                self.onOutsideClick()
                return nil
            }
        }

        func uninstall() {
            if let keyMonitor {
                NSEvent.removeMonitor(keyMonitor)
                self.keyMonitor = nil
            }
            if let mouseMonitor {
                NSEvent.removeMonitor(mouseMonitor)
                self.mouseMonitor = nil
            }
        }
    }
}

struct StatusBar: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var position: ReadingPosition
    let palette: LitePalette

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "doc.text")
                .font(.system(size: 10))
            Text(model.currentURL?.path ?? "LiteMD")
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer()
            if model.document != nil {
                let count = model.documentCharacterCount
                Text(tr("已读 %d%%", Int(position.percent.rounded())))
                Text("|")
                Text(tr("%d 字", count))
                Text("|")
                Text(tr("剩余约 %d 分钟", remainingMinutes(count)))
            } else {
                Text(tr("就绪"))
            }
        }
        .font(LiteFonts.mono(10))
        .foregroundColor(palette.muted)
        .padding(.horizontal, 14)
        .frame(height: 28)
        .background(palette.bg)
        .overlay(alignment: .top) {
            Rectangle().fill(palette.lineSubtle).frame(height: 1)
        }
    }

    private func remainingMinutes(_ characters: Int) -> Int {
        let remaining = Double(characters) * (1.0 - min(100, max(0, position.percent)) / 100.0)
        return max(1, Int(ceil(remaining / 400.0)))
    }
}

struct ToastView: View {
    let message: String
    let palette: LitePalette

    var body: some View {
        Text(message)
            .font(LiteFonts.sans(12, weight: .medium))
            .foregroundColor(palette.text)
            .padding(.horizontal, 16)
            .padding(.vertical, 9)
            .background(palette.surface)
            .clipShape(Capsule())
            .overlay(Capsule().stroke(palette.line, lineWidth: 1))
            .shadow(color: Color.black.opacity(0.16), radius: 12, x: 0, y: 4)
    }
}
