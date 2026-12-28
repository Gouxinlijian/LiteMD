import AppKit
import Foundation
import ImageIO
import SwiftUI

private enum ParagraphSegment {
    case text([Inline])
    case image(url: String, alt: String)
}

private enum ReaderImageState {
    case loading
    case loaded(NSImage)
    case failed
}

@MainActor
final class ReaderState: ObservableObject {
    var visibleIndices = Set<Int>()
    var visibleIndex = 0
    private var documentKey = ""
    let accelerator = ScrollWheelAccelerator()

    func begin(blockCount: Int, documentID: String?, prefs: Preferences, contentWidth: CGFloat) {
        let doc = documentID ?? ""
        guard doc != documentKey else { return }
        documentKey = doc
        visibleIndices.removeAll()
        visibleIndex = 0
    }

    func noteVisible(_ index: Int) {
        visibleIndices.insert(index)
    }

    func noteHidden(_ index: Int) {
        visibleIndices.remove(index)
    }

    func currentIndex(blockCount: Int) -> Int {
        guard blockCount > 0 else { return 0 }
        let index = visibleIndices.min() ?? visibleIndex
        return min(max(index, 0), blockCount - 1)
    }
}

@MainActor
final class ScrollWheelAccelerator {
    weak var scrollView: NSScrollView?
    private var monitor: Any?
    private var lastEventTime: TimeInterval = 0
    private var wheelVelocity: CGFloat = 0
    private var lastDirection: CGFloat = 0

    func attach(_ scroll: NSScrollView) {
        scrollView = scroll
        guard monitor == nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { [weak self] event in
            guard let self else { return event }
            return self.handle(event) ? nil : event
        }
    }

    private func handle(_ event: NSEvent) -> Bool {
        guard let scroll = scrollView, let window = scroll.window, event.window === window else { return false }
        // Trackpad scrolling keeps native momentum and acceleration.
        guard !event.hasPreciseScrollingDeltas else { return false }
        let rawDelta = event.scrollingDeltaY
        guard rawDelta != 0 else { return false }
        let point = scroll.convert(event.locationInWindow, from: nil)
        guard scroll.bounds.contains(point) else { return false }
        guard let document = scroll.documentView else { return false }

        let now = ProcessInfo.processInfo.systemUptime
        let elapsed = lastEventTime == 0 ? 1.0 / 120.0 : max(1.0 / 240.0, min(0.15, now - lastEventTime))
        let direction: CGFloat = rawDelta >= 0 ? 1 : -1
        if direction != lastDirection {
            wheelVelocity = 0
            lastDirection = direction
        }
        let base = -rawDelta * 36.0
        let instantaneous = abs(base) / CGFloat(elapsed)
        wheelVelocity = wheelVelocity * 0.8 + instantaneous * 0.2
        let boost = 1.0 + min(2.0, wheelVelocity / 900.0)
        let delta = base * boost
        lastEventTime = now

        let clip = scroll.contentView
        let viewport = clip.bounds.height
        let content = document.frame.height
        let maxY = max(0, content - viewport)
        let current: CGFloat
        if document.isFlipped {
            current = clip.bounds.origin.y
        } else {
            current = max(0, content - viewport - clip.bounds.origin.y)
        }
        let next = min(max(0, current + delta), maxY)
        let raw = document.isFlipped ? next : max(0, content - viewport - next)
        clip.scroll(to: NSPoint(x: clip.bounds.origin.x, y: raw))
        scroll.reflectScrolledClipView(clip)
        return true
    }
}

@MainActor
private final class ReaderProgressTracker: ObservableObject {
    private var lastPercent = 0.0
    private var lastVisibleIndex = -1
    private var lastChangeTime = ProcessInfo.processInfo.systemUptime
    private var flushTask: Task<Void, Never>?

    func update(percent: Double, visibleIndex: Int, model: AppModel) {
        lastPercent = min(100, max(0, percent))
        lastVisibleIndex = visibleIndex
        model.updateReadingPosition(firstVisibleBlock: max(0, visibleIndex), percent: lastPercent)
        scheduleFlush(model: model)
    }

    func updateVisible(_ index: Int, model: AppModel) {
        lastVisibleIndex = index
        model.updateReadingAnchor(firstVisibleBlock: max(0, index))
        scheduleFlush(model: model)
    }

    private func scheduleFlush(model: AppModel) {
        lastChangeTime = ProcessInfo.processInfo.systemUptime
        guard flushTask == nil else { return }
        flushTask = Task { [weak self, weak model] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 120_000_000)
                guard let self, !Task.isCancelled else { return }
                let elapsed = ProcessInfo.processInfo.systemUptime - self.lastChangeTime
                if elapsed >= 0.30 {
                    self.flushTask = nil
                    model?.recordProgress(
                        firstVisibleBlock: max(0, self.lastVisibleIndex),
                        percent: self.lastPercent
                    )
                    return
                }
            }
        }
    }

    func reset() {
        flushTask?.cancel()
        flushTask = nil
        lastPercent = 0
        lastVisibleIndex = -1
        lastChangeTime = ProcessInfo.processInfo.systemUptime
    }
}

private struct ScrollMetricsObserver: NSViewRepresentable {
    let onChange: (CGFloat, CGFloat, CGFloat) -> Void
    let onAttach: (NSScrollView) -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(onChange: onChange, onAttach: onAttach)
    }

    func makeNSView(context: Context) -> NSView {
        let view = NSView(frame: .zero)
        context.coordinator.attach(to: view)
        DispatchQueue.main.async { context.coordinator.attach(to: view) }
        return view
    }

    func updateNSView(_ nsView: NSView, context: Context) {
        context.coordinator.onChange = onChange
        context.coordinator.onAttach = onAttach
        if context.coordinator.scrollView == nil {
            context.coordinator.attach(to: nsView)
        }
    }

    static func dismantleNSView(_ nsView: NSView, coordinator: Coordinator) {
        coordinator.detach()
    }

    final class Coordinator {
        var onChange: (CGFloat, CGFloat, CGFloat) -> Void
        var onAttach: (NSScrollView) -> Void
        weak var scrollView: NSScrollView?
        private var tokens: [NSObjectProtocol] = []

        init(
            onChange: @escaping (CGFloat, CGFloat, CGFloat) -> Void,
            onAttach: @escaping (NSScrollView) -> Void
        ) {
            self.onChange = onChange
            self.onAttach = onAttach
        }

        func attach(to view: NSView) {
            guard scrollView == nil else { return }
            var candidate: NSView? = view
            while let current = candidate {
                if let scroll = current as? NSScrollView {
                    install(scroll)
                    return
                }
                candidate = current.superview
            }
            if let scroll = view.enclosingScrollView {
                install(scroll)
            }
        }

        private func install(_ scroll: NSScrollView) {
            guard scrollView == nil else { return }
            scrollView = scroll
            onAttach(scroll)
            let clip = scroll.contentView
            clip.postsBoundsChangedNotifications = true
            clip.postsFrameChangedNotifications = true
            tokens.append(NotificationCenter.default.addObserver(
                forName: NSView.boundsDidChangeNotification,
                object: clip,
                queue: .main
            ) { [weak self] _ in
                self?.notify()
            })
            tokens.append(NotificationCenter.default.addObserver(
                forName: NSView.frameDidChangeNotification,
                object: clip,
                queue: .main
            ) { [weak self] _ in
                self?.notify()
            })
            if let document = scroll.documentView {
                document.postsFrameChangedNotifications = true
                tokens.append(NotificationCenter.default.addObserver(
                    forName: NSView.frameDidChangeNotification,
                    object: document,
                    queue: .main
                ) { [weak self] _ in
                    self?.notify()
                })
            }
            DispatchQueue.main.async { [weak self] in
                self?.notify()
            }
        }

        func detach() {
            for token in tokens {
                NotificationCenter.default.removeObserver(token)
            }
            tokens.removeAll()
            scrollView = nil
        }

        private func notify() {
            guard let scroll = scrollView, let document = scroll.documentView else { return }
            let clip = scroll.contentView
            let viewport = clip.bounds.height
            let content = document.frame.height
            guard viewport > 0, content > 0 else { return }
            let raw = clip.bounds.origin.y
            let offset: CGFloat
            if document.isFlipped {
                offset = raw
            } else {
                offset = max(0, content - viewport - raw)
            }
            onChange(max(0, offset), viewport, content)
        }
    }
}

struct DocumentReaderView: View {
    @EnvironmentObject private var model: AppModel
    let palette: LitePalette
    let dark: Bool

    @StateObject private var state = ReaderState()
    @StateObject private var tracker = ReaderProgressTracker()
    private let topPadding: CGFloat = 56

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView(.vertical) {
                let blocks = model.document?.blocks
                let blockCount = blocks?.count ?? 0
                let activeSearchBlock: Int? = {
                    guard model.searchVisible,
                          model.searchMatches.indices.contains(model.currentMatchIndex) else { return nil }
                    return model.searchMatches[model.currentMatchIndex].blockIndex
                }()
                let activeSearchQuery = activeSearchBlock == nil ? nil : model.searchQuery
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(0..<blockCount, id: \.self) { index in
                        if let block = blocks?[index] {
                            MarkdownBlockView(
                                block: block,
                                palette: palette,
                                dark: dark,
                                depth: 0,
                                prefs: model.prefs,
                                baseURL: model.currentURL,
                                highlightQuery: activeSearchBlock == index ? activeSearchQuery : nil
                            )
                            .id(index)
                            .onAppear {
                                state.noteVisible(index)
                                let visible = state.currentIndex(blockCount: blockCount)
                                state.visibleIndex = visible
                                tracker.updateVisible(visible, model: model)
                            }
                            .onDisappear {
                                state.noteHidden(index)
                            }
                        }
                    }
                }
                .frame(maxWidth: contentMaxWidth, alignment: .leading)
                .padding(.horizontal, 56)
                .padding(.top, topPadding)
                .padding(.bottom, 64)
                .frame(maxWidth: .infinity, alignment: .center)
                .background(
                    ScrollMetricsObserver(
                        onChange: { offset, viewport, content in
                            guard blockCount > 0 else { return }
                            let maxOffset = max(content - viewport, 1)
                            let ratio = min(1, max(0, offset / maxOffset))
                            let percent = ratio * 100
                            let approximate = min(
                                blockCount - 1,
                                max(0, Int((Double(blockCount - 1) * ratio).rounded()))
                            )
                            let visible: Int
                            if state.visibleIndices.isEmpty {
                                visible = approximate
                            } else {
                                visible = state.currentIndex(blockCount: blockCount)
                                state.visibleIndex = visible
                            }
                            tracker.update(percent: percent, visibleIndex: visible, model: model)
                        },
                        onAttach: { scroll in
                            state.accelerator.attach(scroll)
                        }
                    )
                )
                .coordinateSpace(name: "readerSpace")
            }
            .onAppear {
                state.begin(
                    blockCount: model.document?.blocks.count ?? 0,
                    documentID: model.document?.id,
                    prefs: model.prefs,
                    contentWidth: resolvedContentWidth
                )
                DispatchQueue.main.async {
                    handlePending(proxy: proxy, animated: false)
                }
            }
            .onChange(of: model.restoreRequest) { request in
                if request != nil {
                    DispatchQueue.main.async {
                        handlePending(proxy: proxy, animated: false)
                    }
                }
            }
            .onChange(of: model.scrollTarget) { target in
                if target != nil {
                    DispatchQueue.main.async {
                        handlePending(proxy: proxy, animated: true)
                    }
                }
            }
            .onChange(of: model.document?.id) { _ in
                state.begin(
                    blockCount: model.document?.blocks.count ?? 0,
                    documentID: model.document?.id,
                    prefs: model.prefs,
                    contentWidth: resolvedContentWidth
                )
                tracker.reset()
                DispatchQueue.main.async {
                    handlePending(proxy: proxy, animated: false)
                }
            }
            .onChange(of: model.prefs) { _ in
                let blockCount = model.document?.blocks.count ?? 0
                let anchor = state.currentIndex(blockCount: blockCount)
                DispatchQueue.main.async {
                    proxy.scrollTo(anchor, anchor: .top)
                }
            }
        }
    }

    private var resolvedContentWidth: CGFloat {
        let width = CGFloat(model.prefs.contentWidth)
        return width > 0 ? width : 800
    }

    private var contentMaxWidth: CGFloat {
        let width = CGFloat(model.prefs.contentWidth)
        return width > 0 ? width : .infinity
    }

    private func handlePending(proxy: ScrollViewProxy, animated: Bool) {
        if let request = model.consumeRestoreRequest() {
            let index: Int
            if let anchor = request.anchor, let found = model.blockIndex(forAnchor: anchor) {
                index = found
            } else {
                index = model.approximateIndex(forPercent: request.percent)
            }
            scroll(proxy, to: index, animated: animated)
        } else if let target = model.consumeScrollTarget() {
            scroll(
                proxy,
                to: target.blockIndex,
                anchor: target.anchor == .center ? .center : .top,
                animated: animated
            )
        }
    }

    private func scroll(
        _ proxy: ScrollViewProxy,
        to index: Int,
        anchor: UnitPoint = .top,
        animated: Bool
    ) {
        let count = model.document?.blocks.count ?? 0
        guard count > 0 else { return }
        let target = min(max(index, 0), count - 1)
        let perform = {
            proxy.scrollTo(target, anchor: anchor)
        }
        if animated {
            withAnimation(.easeInOut(duration: 0.18)) {
                perform()
            }
        } else {
            DispatchQueue.main.async {
                perform()
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.08) { perform() }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.22) { perform() }
            }
        }
    }
}

struct MarkdownBlockView: View {
    let block: Block
    let palette: LitePalette
    let dark: Bool
    let depth: Int
    let prefs: Preferences
    let baseURL: URL?
    var highlightQuery: String? = nil

    private var baseSize: CGFloat { CGFloat(prefs.fontSize) }
    private var lineHeight: CGFloat { CGFloat(prefs.lineHeight) }

    var body: some View {
        switch block {
        case .heading(let level, _, let inlines):
            headingView(level: level, inlines: inlines)
        case .paragraph(let inlines):
            paragraphView(inlines)
        case .codeBlock(let language, let code):
            codeBlockView(language: language, code: code)
        case .list(let ordered, let start, let items):
            listView(ordered: ordered, start: start, items: items)
        case .blockQuote(let blocks):
            blockQuoteView(blocks: blocks)
        case .table(let alignments, let header, let rows):
            tableView(alignments: alignments, header: header, rows: rows)
        case .html(let html):
            Text(html)
                .font(LiteFonts.mono(baseSize * 0.78))
                .foregroundColor(palette.muted)
                .padding(.bottom, depth == 0 ? 16 : 6)
        case .rule:
            Rectangle()
                .fill(palette.readingRule)
                .frame(height: 1)
                .padding(.vertical, 22)
        }
    }

    // MARK: - Inline

    private var highlightBackground: Color {
        Color(hex: 0xFFD54F).opacity(dark ? 0.35 : 0.55)
    }

    private func highlightedText(
        _ text: String,
        query: String?,
        baseBackground: Color? = nil
    ) -> AttributedString {
        func plain(_ value: String) -> AttributedString {
            var piece = AttributedString(value)
            if let baseBackground {
                piece.backgroundColor = baseBackground
            }
            return piece
        }
        guard let query, !query.isEmpty else { return plain(text) }
        var result = AttributedString()
        var searchStart = text.startIndex
        while let range = text.range(
            of: query,
            options: [.caseInsensitive],
            range: searchStart..<text.endIndex
        ) {
            if searchStart < range.lowerBound {
                result.append(plain(String(text[searchStart..<range.lowerBound])))
            }
            var piece = plain(String(text[range]))
            piece.backgroundColor = highlightBackground
            result.append(piece)
            searchStart = range.upperBound
        }
        if searchStart < text.endIndex {
            result.append(plain(String(text[searchStart...])))
        }
        return result
    }

    private func attributed(
        _ inlines: [Inline],
        size: CGFloat,
        highlightQuery: String? = nil
    ) -> AttributedString {
        var result = AttributedString()
        for inline in inlines {
            switch inline {
            case .text(let text):
                result.append(highlightedText(text, query: highlightQuery))
            case .emphasis(let children):
                var piece = attributed(children, size: size, highlightQuery: highlightQuery)
                piece.inlinePresentationIntent = .emphasized
                result.append(piece)
            case .strong(let children):
                var piece = attributed(children, size: size, highlightQuery: highlightQuery)
                piece.inlinePresentationIntent = .stronglyEmphasized
                result.append(piece)
            case .strikethrough(let children):
                var piece = attributed(children, size: size, highlightQuery: highlightQuery)
                piece.strikethroughStyle = .single
                result.append(piece)
            case .code(let code):
                var piece = highlightedText(code, query: highlightQuery, baseBackground: palette.surface2)
                piece.font = LiteFonts.mono(size * 0.88)
                piece.foregroundColor = palette.readingInk
                result.append(piece)
            case .link(let url, let children):
                var piece = attributed(children, size: size, highlightQuery: highlightQuery)
                if url.hasPrefix("#") {
                    let anchor = String(url.dropFirst())
                    if let encoded = anchor.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed),
                       let target = URL(string: "litemd-anchor:///\(encoded)") {
                        piece.link = target
                    }
                } else if let target = URL(string: url) {
                    piece.link = target
                }
                piece.foregroundColor = palette.accent
                piece.underlineStyle = .single
                result.append(piece)
            case .image(_, let alt):
                var piece = highlightedText("[\(alt)]", query: highlightQuery)
                piece.foregroundColor = palette.muted
                result.append(piece)
            case .hardBreak, .softBreak:
                result.append(AttributedString(" "))
            case .html(let html):
                result.append(highlightedText(html, query: highlightQuery))
            }
        }
        return result
    }

    private func bodyFont(_ size: CGFloat) -> Font {
        switch prefs.fontFamily {
        case "serif":
            return .custom("Songti SC", size: size)
        case "yahei":
            return .custom("PingFang SC", size: size)
        case "sans":
            return .system(size: size)
        case "mono":
            return .system(size: size, design: .monospaced)
        default:
            return .custom("Songti SC", size: size)
        }
    }

    private func headingView(level: Int, inlines: [Inline]) -> some View {
        let scale: CGFloat
        switch level {
        case 1: scale = 2.75
        case 2: scale = 1.7
        case 3: scale = 1.1
        case 4: scale = 1.0
        default: scale = 0.94
        }
        let size = baseSize * scale
        let font: Font
        switch level {
        case 1, 2:
            font = LiteFonts.serif(size, weight: .semibold)
        default:
            font = LiteFonts.sans(size, weight: .semibold)
        }
        let top: CGFloat
        let bottom: CGFloat
        switch level {
        case 1: top = depth == 0 ? 0 : 8; bottom = 14
        case 2: top = depth == 0 ? 26 : 8; bottom = 10
        case 3: top = depth == 0 ? 18 : 8; bottom = 8
        default: top = 10; bottom = 6
        }
        return Text(attributed(inlines, size: size, highlightQuery: highlightQuery))
            .font(font)
            .foregroundColor(palette.readingInk)
            .lineSpacing(size * 0.14)
            .padding(.top, top)
            .padding(.bottom, bottom)
            .textSelection(.enabled)
    }

    private func paragraphView(_ inlines: [Inline]) -> some View {
        Group {
            if hasImage(inlines) {
                paragraphWithImages(inlines)
            } else {
                Text(attributed(inlines, size: baseSize, highlightQuery: highlightQuery))
                    .font(bodyFont(baseSize))
                    .foregroundColor(palette.readingInk)
                    .lineSpacing(max(0, baseSize * (lineHeight - 1.25)))
                    .padding(.bottom, depth == 0 ? max(16, baseSize * 1.25) : 5)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
        }
    }

    private func hasImage(_ inlines: [Inline]) -> Bool {
        inlines.contains { inline in
            if case .image = inline { return true }
            return false
        }
    }

    private func paragraphWithImages(_ inlines: [Inline]) -> some View {
        let spacing = max(0, baseSize * (lineHeight - 1.25))
        let segments = splitSegments(inlines)
        return VStack(alignment: .leading, spacing: 8) {
            ForEach(Array(segments.enumerated()), id: \.offset) { _, segment in
                switch segment {
                case .text(let part):
                    Text(attributed(part, size: baseSize, highlightQuery: highlightQuery))
                        .font(bodyFont(baseSize))
                        .foregroundColor(palette.readingInk)
                        .lineSpacing(spacing)
                        .fixedSize(horizontal: false, vertical: true)
                        .textSelection(.enabled)
                case .image(let url, let alt):
                    ReaderImageView(
                        url: url,
                        alt: alt,
                        palette: palette,
                        baseURL: baseURL,
                        captionSize: baseSize * 0.78
                    )
                }
            }
        }
        .padding(.bottom, depth == 0 ? max(16, baseSize * 1.25) : 5)
    }

    private func splitSegments(_ inlines: [Inline]) -> [ParagraphSegment] {
        var segments: [ParagraphSegment] = []
        var buffer: [Inline] = []
        for inline in inlines {
            if case .image(let url, let alt) = inline {
                if !buffer.isEmpty {
                    segments.append(.text(buffer))
                    buffer.removeAll()
                }
                segments.append(.image(url: url, alt: alt))
            } else {
                buffer.append(inline)
            }
        }
        if !buffer.isEmpty {
            segments.append(.text(buffer))
        }
        return segments
    }

    private func codeBlockView(language: String?, code: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if let language, !language.isEmpty {
                Text(language.uppercased())
                    .font(LiteFonts.sans(10.5, weight: .semibold))
                    .foregroundColor(Color(hex: 0x9C9385))
                    .tracking(1.0)
            }
            ScrollView(.horizontal, showsIndicators: false) {
                Text(highlightedText(code, query: highlightQuery))
                    .font(LiteFonts.mono(baseSize * 0.88))
                    .foregroundColor(Color(hex: 0xEEE7D9))
                    .lineSpacing(6)
                    .textSelection(.enabled)
                    .padding(.vertical, 2)
            }
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(hex: 0x25211B))
        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
        .padding(.vertical, 8)
        .padding(.bottom, depth == 0 ? 8 : 4)
    }

    private func listView(ordered: Bool, start: Int?, items: [ListItem]) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(items.enumerated()), id: \.offset) { index, item in
                HStack(alignment: .top, spacing: 10) {
                    listMarker(ordered: ordered, number: (start ?? 1) + index, item: item)
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(Array(item.blocks.enumerated()), id: \.offset) { _, child in
                            MarkdownBlockView(
                                block: child,
                                palette: palette,
                                dark: dark,
                                depth: depth + 1,
                                prefs: prefs,
                                baseURL: baseURL,
                                highlightQuery: highlightQuery
                            )
                        }
                    }
                }
                .padding(.vertical, 2)
            }
        }
        .padding(.leading, 4)
        .padding(.bottom, depth == 0 ? 16 : 4)
    }

    private func listMarker(ordered: Bool, number: Int, item: ListItem) -> some View {
        Group {
            if let checked = item.checked {
                Image(systemName: checked ? "checkmark.square.fill" : "square")
                    .font(.system(size: baseSize * 0.95))
                    .foregroundColor(checked ? palette.primary : palette.muted)
            } else if ordered {
                Text("\(number).")
                    .font(LiteFonts.sans(baseSize * 0.9, weight: .medium))
                    .foregroundColor(palette.muted)
            } else {
                Text("•")
                    .font(LiteFonts.sans(baseSize * 1.1, weight: .semibold))
                    .foregroundColor(palette.muted)
            }
        }
        .frame(minWidth: 18, alignment: .leading)
        .padding(.top, baseSize * 0.28)
    }

    private func blockQuoteView(blocks: [Block]) -> some View {
        HStack(alignment: .top, spacing: 20) {
            Rectangle()
                .fill(palette.primary)
                .frame(width: 2)
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(blocks.enumerated()), id: \.offset) { _, child in
                    MarkdownBlockView(
                        block: child,
                        palette: palette,
                        dark: dark,
                        depth: depth + 1,
                        prefs: prefs,
                        baseURL: baseURL,
                        highlightQuery: highlightQuery
                    )
                }
            }
        }
        .padding(.vertical, 12)
        .padding(.trailing, 8)
        .padding(.bottom, depth == 0 ? 8 : 2)
    }

    private func tableView(alignments: [String], header: [[Inline]], rows: [[[Inline]]]) -> some View {
        let columns = max(header.count, rows.map { $0.count }.max() ?? 0)
        return Group {
            if columns > 0 {
                VStack(alignment: .leading, spacing: 0) {
                    if !header.isEmpty {
                        tableRow(
                            cells: header,
                            alignments: alignments,
                            columns: columns,
                            isHeader: true
                        )
                    }
                    ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                        tableRow(
                            cells: row,
                            alignments: alignments,
                            columns: columns,
                            isHeader: false
                        )
                    }
                }
                .padding(.vertical, 4)
                .padding(.bottom, depth == 0 ? 14 : 4)
            }
        }
    }

    private func tableRow(
        cells: [[Inline]],
        alignments: [String],
        columns: Int,
        isHeader: Bool
    ) -> some View {
        HStack(alignment: .top, spacing: 18) {
            ForEach(0..<columns, id: \.self) { column in
                let inlines = column < cells.count ? cells[column] : []
                let alignment = column < alignments.count ? alignments[column] : "none"
                Text(attributed(inlines, size: baseSize * 0.82, highlightQuery: highlightQuery))
                    .font(LiteFonts.sans(baseSize * 0.82, weight: isHeader ? .semibold : .regular))
                    .foregroundColor(isHeader ? palette.muted : palette.readingInk)
                    .frame(maxWidth: .infinity, alignment: tableAlignment(alignment))
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
        }
        .padding(.vertical, 9)
        .overlay(alignment: .bottom) {
            Rectangle()
                .fill(isHeader ? palette.readingRule : palette.lineSubtle)
                .frame(height: 1)
        }
    }

    private func tableAlignment(_ value: String) -> Alignment {
        switch value {
        case "left": return .leading
        case "center": return .center
        case "right": return .trailing
        default: return .leading
        }
    }
}

@MainActor
private final class ReaderImageCache {
    static let shared = ReaderImageCache()
    private let cache = NSCache<NSString, NSImage>()
    private let maxPixelSize = 1200

    private init() {
        cache.totalCostLimit = 64 * 1024 * 1024
        cache.countLimit = 64
    }

    func image(for key: String) -> NSImage? {
        cache.object(forKey: key as NSString)
    }

    func store(_ image: NSImage, for key: String) {
        let cost = Int(max(1, image.size.width * image.size.height * 4))
        cache.setObject(image, forKey: key as NSString, cost: cost)
    }

    var pixelLimit: Int { maxPixelSize }
}

private func downsampleImage(data: Data, maxPixelSize: Int) -> NSImage? {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
    let options: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceThumbnailMaxPixelSize: maxPixelSize,
        kCGImageSourceShouldCacheImmediately: true,
    ]
    guard let cgImage = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else {
        return nil
    }
    return NSImage(cgImage: cgImage, size: NSSize(width: cgImage.width, height: cgImage.height))
}

private struct ReaderImageView: View {
    let url: String
    let alt: String
    let palette: LitePalette
    let baseURL: URL?
    let captionSize: CGFloat

    @StateObject private var imageState = LocalState<ReaderImageState>(.loading)

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            switch imageState.value {
            case .loading:
                Text(tr("图片加载中…"))
                    .font(LiteFonts.sans(captionSize))
                    .foregroundColor(palette.muted)
                    .padding(.vertical, 8)
            case .loaded(let image):
                Image(nsImage: image)
                    .resizable()
                    .scaledToFit()
                    .frame(maxWidth: .infinity, maxHeight: 560, alignment: .leading)
                    .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                if !alt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    Text(alt)
                        .font(LiteFonts.sans(captionSize))
                        .foregroundColor(palette.muted)
                        .fixedSize(horizontal: false, vertical: true)
                }
            case .failed:
                Text(alt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? tr("[图片加载失败]") : tr("[图片：%@]", alt))
                    .font(LiteFonts.sans(captionSize))
                    .foregroundColor(palette.muted)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .task(id: "\(url)|\(baseURL?.path ?? "")") {
            await load()
        }
    }

    @MainActor
    private func load() async {
        imageState.value = .loading
        guard let resolved = resolveImageURL(url, relativeTo: baseURL) else {
            imageState.value = .failed
            return
        }
        let cacheKey = "\(resolved.absoluteString)|\(ReaderImageCache.shared.pixelLimit)"
        if let cached = ReaderImageCache.shared.image(for: cacheKey) {
            imageState.value = .loaded(cached)
            return
        }
        if resolved.isFileURL {
            let data = await Task.detached(priority: .userInitiated) {
                try? Data(contentsOf: resolved)
            }.value
            guard !Task.isCancelled else { return }
            if let data, let image = downsampleImage(data: data, maxPixelSize: ReaderImageCache.shared.pixelLimit) {
                ReaderImageCache.shared.store(image, for: cacheKey)
                imageState.value = .loaded(image)
            } else {
                imageState.value = .failed
            }
            return
        }
        guard let scheme = resolved.scheme?.lowercased(), scheme == "http" || scheme == "https" else {
            imageState.value = .failed
            return
        }
        do {
            let (data, response) = try await URLSession.shared.data(from: resolved)
            if let http = response as? HTTPURLResponse, !(200..<300).contains(http.statusCode) {
                imageState.value = .failed
                return
            }
            guard !Task.isCancelled else { return }
            if let image = downsampleImage(data: data, maxPixelSize: ReaderImageCache.shared.pixelLimit) {
                ReaderImageCache.shared.store(image, for: cacheKey)
                imageState.value = .loaded(image)
            } else {
                imageState.value = .failed
            }
        } catch {
            imageState.value = .failed
        }
    }
}

private func resolveImageURL(_ raw: String, relativeTo baseURL: URL?) -> URL? {
    let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !trimmed.isEmpty else { return nil }
    if let url = URL(string: trimmed), let scheme = url.scheme?.lowercased() {
        return ["http", "https", "file"].contains(scheme) ? url : nil
    }
    let decoded = trimmed.removingPercentEncoding ?? trimmed
    if decoded.hasPrefix("/") {
        return URL(fileURLWithPath: decoded)
    }
    guard let baseURL else { return nil }
    let candidate = baseURL.deletingLastPathComponent()
        .appendingPathComponent(decoded)
        .standardizedFileURL
    return FileManager.default.fileExists(atPath: candidate.path) ? candidate : nil
}
