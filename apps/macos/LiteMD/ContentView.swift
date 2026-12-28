import SwiftUI
import Combine

final class DocumentModel: ObservableObject {
    @Published private(set) var document: RenderDocument?
    @Published private(set) var errorMessage: String?
    @Published private(set) var parseCount = 0

    func load(source: String) {
        do {
            let json = try parseMarkdownJson(documentId: "m1-sample", source: source)
            document = try JSONDecoder().decode(RenderDocument.self, from: Data(json.utf8))
            errorMessage = nil
            parseCount += 1
        } catch {
            errorMessage = "解析失败：\(error)"
        }
    }
}

struct ContentView: View {
    @StateObject private var model = DocumentModel()

    private let sampleSource = """
    # LiteMD M1 验证

    这段文字来自 **Rust 内核** 解析，经 UniFFI 交给 *SwiftUI* 渲染。

    > 右侧按钮会重新调用 Rust。

    ```rust
    let doc = parse_markdown("m1", source);
    ```

    - [x] pulldown-cmark 解析
    - [ ] 表格、脚注（M2）

    1. 第一项
    2. 第二项

    ---

    ## 小节

    含 `inline code` 与 [链接](https://example.com)。
    """

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("LiteMD · Rust 内核验证")
                    .font(.headline)
                Spacer()
                if let document = model.document {
                    Text("\(document.blocks.count) blocks · 第 \(model.parseCount) 次解析")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Button("重新解析") { model.load(source: sampleSource) }
            }
            .padding(12)
            Divider()

            if let errorMessage = model.errorMessage {
                Text(errorMessage)
                    .foregroundStyle(.red)
                    .padding()
            }

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    ForEach(Array((model.document?.blocks ?? []).enumerated()), id: \.offset) { _, block in
                        BlockView(block: block)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(16)
            }
        }
        .frame(minWidth: 560, minHeight: 460)
        .onAppear { model.load(source: sampleSource) }
    }
}

struct BlockView: View {
    let block: Block

    var body: some View {
        switch block {
        case .heading(let level, _, let inlines):
            Text(inlines.plainText)
                .font(headingFont(level: level))
                .bold()
                .padding(.top, 6)
        case .paragraph(let inlines):
            Text(inlines.plainText)
        case .codeBlock(_, let code):
            Text(code)
                .font(.system(.body, design: .monospaced))
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(8)
                .background(Color.secondary.opacity(0.1))
                .cornerRadius(6)
        case .list(let ordered, let start, let items):
            VStack(alignment: .leading, spacing: 4) {
                ForEach(Array(items.enumerated()), id: \.offset) { index, item in
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(marker(ordered: ordered, start: start, index: index, checked: item.checked))
                        VStack(alignment: .leading, spacing: 4) {
                            ForEach(Array(item.blocks.enumerated()), id: \.offset) { _, child in
                                BlockView(block: child)
                            }
                        }
                    }
                }
            }
        case .blockQuote(let blocks):
            HStack(alignment: .top, spacing: 8) {
                Rectangle()
                    .fill(Color.secondary.opacity(0.4))
                    .frame(width: 3)
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(Array(blocks.enumerated()), id: \.offset) { _, child in
                        BlockView(block: child)
                    }
                }
            }
            .padding(.leading, 4)
        case .html(let html):
            Text(html)
                .font(.system(.body, design: .monospaced))
                .foregroundStyle(.secondary)
        case .rule:
            Divider()
        }
    }

    private func headingFont(level: Int) -> Font {
        switch level {
        case 1: return .title
        case 2: return .title2
        case 3: return .title3
        case 4: return .headline
        default: return .subheadline
        }
    }

    private func marker(ordered: Bool, start: Int?, index: Int, checked: Bool?) -> String {
        if let checked {
            return checked ? "☑" : "☐"
        }
        if ordered {
            return "\((start ?? 1) + index)."
        }
        return "•"
    }
}
