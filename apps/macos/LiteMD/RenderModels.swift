import Foundation

struct RenderDocument: Decodable {
    let id: String
    let blocks: [Block]
    let outline: [OutlineItem]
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
    case html(html: String)
    case rule

    private enum CodingKeys: String, CodingKey {
        case type, level, anchor, inlines, language, code, ordered, start, items, blocks, html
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
