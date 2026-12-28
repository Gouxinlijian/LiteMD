import Foundation

final class LazyBlocks: RandomAccessCollection {
    typealias Index = Int
    typealias Element = Block

    private let handle: DocumentHandle
    private let total: Int
    private var cache: [Int: Block] = [:]
    private var cacheOrder: [Int] = []
    private let cacheLimit = 128
    private let lock = NSLock()

    init(handle: DocumentHandle) {
        self.handle = handle
        self.total = Int(handle.blockCount())
    }

    var startIndex: Int { 0 }
    var endIndex: Int { total }

    func index(after i: Int) -> Int { i + 1 }

    func index(before i: Int) -> Int { i - 1 }

    subscript(position: Int) -> Block {
        guard position >= 0, position < total else {
            return .paragraph(inlines: [])
        }
        lock.lock()
        if let cached = cache[position] {
            lock.unlock()
            return cached
        }
        lock.unlock()
        do {
            let json = try handle.blocksJson(start: UInt32(position), count: 1)
            if let decoded = try? makeJSONDecoder().decode([Block].self, from: Data(json.utf8)),
               let block = decoded.first {
                lock.lock()
                if cache[position] == nil {
                    if cacheOrder.count >= cacheLimit {
                        let evicted = cacheOrder.removeFirst()
                        cache.removeValue(forKey: evicted)
                    }
                    cacheOrder.append(position)
                }
                cache[position] = block
                lock.unlock()
                return block
            }
        } catch {
            // 文档已切换或句柄失效时返回空块，下一次完整重开文档会重新加载。
        }
        return .paragraph(inlines: [])
    }
}

/// 目录按页从 Rust 核心读取，避免打开大文档时为数十万标题创建常驻对象。
final class LazyOutline: RandomAccessCollection {
    typealias Index = Int
    typealias Element = OutlineItem

    private let handle: DocumentHandle?
    private var total: Int
    private let pageSize = 64
    private var pages: [Int: [OutlineItem]] = [:]
    private var pageOrder: [Int] = []
    private let pageLimit = 8
    private let lock = NSLock()

    init(handle: DocumentHandle) {
        self.handle = handle
        self.total = Int(handle.outlineSectionCount())
    }

    private init() {
        self.handle = nil
        self.total = 0
    }

    static let empty = LazyOutline()

    var startIndex: Int { 0 }
    var endIndex: Int { total }

    func index(after i: Int) -> Int { i + 1 }
    func index(before i: Int) -> Int { i - 1 }

    func reloadCount() {
        guard let handle else { return }
        total = Int(handle.outlineSectionCount())
    }

    subscript(position: Int) -> OutlineItem {
        let placeholder = OutlineItem(level: 0, anchor: "", title: "")
        guard let handle, position >= 0, position < total else { return placeholder }
        let page = position / pageSize
        lock.lock()
        if let cached = pages[page], position - page * pageSize < cached.count {
            let item = cached[position - page * pageSize]
            lock.unlock()
            return item
        }
        lock.unlock()
        let start = page * pageSize
        let count = Swift.min(pageSize, total - start)
        do {
            let json = try handle.outlineSectionRangeJson(
                start: UInt32(start),
                count: UInt32(count)
            )
            let decoded = try makeJSONDecoder().decode([OutlineItem].self, from: Data(json.utf8))
            lock.lock()
            if pages[page] == nil {
                if pageOrder.count >= pageLimit {
                    pages.removeValue(forKey: pageOrder.removeFirst())
                }
                pageOrder.append(page)
            }
            pages[page] = decoded
            lock.unlock()
            let offset = position - start
            return offset < decoded.count ? decoded[offset] : placeholder
        } catch {
            return placeholder
        }
    }
}

struct RenderDocument {
    let id: String
    let blocks: LazyBlocks
    let outline: LazyOutline

    init(id: String, blocks: LazyBlocks, outline: LazyOutline) {
        self.id = id
        self.blocks = blocks
        self.outline = outline
    }
}

struct OutlineItem: Decodable, Identifiable {
    let level: Int
    let anchor: String
    let title: String

    var id: String { anchor }
}

struct ListItem: Decodable {
    let checked: Bool?
    let blocks: [Block]
}

enum Block: Decodable {
    case heading(level: Int, anchor: String, inlines: [Inline])
    case paragraph(inlines: [Inline])
    case codeBlock(language: String?, code: String)
    case list(ordered: Bool, start: Int?, items: [ListItem])
    case blockQuote(blocks: [Block])
    case table(alignments: [String], header: [[Inline]], rows: [[[Inline]]])
    case html(html: String)
    case rule

    private enum CodingKeys: String, CodingKey {
        case type, level, anchor, inlines, language, code, ordered, start, items, blocks,
             alignments, header, rows, html
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let type = try container.decode(String.self, forKey: .type)
        switch type {
        case "heading":
            self = .heading(
                level: try container.decode(Int.self, forKey: .level),
                anchor: try container.decode(String.self, forKey: .anchor),
                inlines: try container.decode([Inline].self, forKey: .inlines)
            )
        case "paragraph":
            self = .paragraph(inlines: try container.decode([Inline].self, forKey: .inlines))
        case "code_block":
            self = .codeBlock(
                language: try container.decodeIfPresent(String.self, forKey: .language),
                code: try container.decode(String.self, forKey: .code)
            )
        case "list":
            self = .list(
                ordered: try container.decode(Bool.self, forKey: .ordered),
                start: try container.decodeIfPresent(Int.self, forKey: .start),
                items: try container.decode([ListItem].self, forKey: .items)
            )
        case "block_quote":
            self = .blockQuote(blocks: try container.decode([Block].self, forKey: .blocks))
        case "table":
            self = .table(
                alignments: try container.decode([String].self, forKey: .alignments),
                header: try container.decode([[Inline]].self, forKey: .header),
                rows: try container.decode([[[Inline]]].self, forKey: .rows)
            )
        case "html":
            self = .html(html: try container.decode(String.self, forKey: .html))
        case "rule":
            self = .rule
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .type,
                in: container,
                debugDescription: "unknown block type: \(type)"
            )
        }
    }
}

enum Inline: Decodable {
    case text(String)
    case emphasis([Inline])
    case strong([Inline])
    case strikethrough([Inline])
    case code(String)
    case link(url: String, children: [Inline])
    case image(url: String, alt: String)
    case hardBreak
    case softBreak
    case html(String)

    private enum CodingKeys: String, CodingKey {
        case type, text, children, url, alt, html
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let type = try container.decode(String.self, forKey: .type)
        switch type {
        case "text":
            self = .text(try container.decode(String.self, forKey: .text))
        case "emphasis":
            self = .emphasis(try container.decode([Inline].self, forKey: .children))
        case "strong":
            self = .strong(try container.decode([Inline].self, forKey: .children))
        case "strikethrough":
            self = .strikethrough(try container.decode([Inline].self, forKey: .children))
        case "code":
            self = .code(try container.decode(String.self, forKey: .text))
        case "link":
            self = .link(
                url: try container.decode(String.self, forKey: .url),
                children: try container.decode([Inline].self, forKey: .children)
            )
        case "image":
            self = .image(
                url: try container.decode(String.self, forKey: .url),
                alt: try container.decode(String.self, forKey: .alt)
            )
        case "hard_break":
            self = .hardBreak
        case "soft_break":
            self = .softBreak
        case "html":
            self = .html(try container.decode(String.self, forKey: .html))
        default:
            throw DecodingError.dataCorruptedError(
                forKey: .type,
                in: container,
                debugDescription: "unknown inline type: \(type)"
            )
        }
    }
}

extension Array where Element == Inline {
    var plainText: String {
        map { inline in
            switch inline {
            case .text(let text), .code(let text): return text
            case .emphasis(let children), .strong(let children),
                 .strikethrough(let children), .link(_, let children):
                return children.plainText
            case .image(_, let alt): return alt
            case .hardBreak, .softBreak: return " "
            case .html: return ""
            }
        }.joined()
    }
}
