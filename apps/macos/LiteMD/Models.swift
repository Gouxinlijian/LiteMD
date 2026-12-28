import Foundation
import SwiftUI

enum ThemePreference: String, Codable, CaseIterable {
    case light
    case dark
    case system

    var label: String {
        switch self {
        case .light: return tr("浅色")
        case .dark: return tr("深色")
        case .system: return tr("跟随系统")
        }
    }

    var colorScheme: ColorScheme? {
        switch self {
        case .light: return .light
        case .dark: return .dark
        case .system: return nil
        }
    }

    func resolvedDark(system: ColorScheme) -> Bool {
        switch self {
        case .light: return false
        case .dark: return true
        case .system: return system == .dark
        }
    }
}

enum LanguagePreference: String, Codable, CaseIterable {
    case zhCn = "zh-CN"
    case en = "en"

    var label: String {
        switch self {
        case .zhCn: return tr("中文")
        case .en: return "English"
        }
    }
}

struct Preferences: Codable, Equatable {
    var theme: ThemePreference = .system
    var language: LanguagePreference = .zhCn
    var fontSize: Double = 16.0
    var fontFamily: String = ""
    var lineHeight: Double = 1.7
    var contentWidth: Double = 800.0
    var codeHighlight: Bool = true
    var autoCheckUpdates: Bool = true

    init() {}

    private enum CodingKeys: String, CodingKey {
        case theme, language, fontSize, fontFamily, lineHeight, contentWidth,
             codeHighlight, autoCheckUpdates
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        theme = try container.decodeIfPresent(ThemePreference.self, forKey: .theme) ?? .system
        language = try container.decodeIfPresent(LanguagePreference.self, forKey: .language) ?? .zhCn
        fontSize = try container.decodeIfPresent(Double.self, forKey: .fontSize) ?? 16.0
        fontFamily = try container.decodeIfPresent(String.self, forKey: .fontFamily) ?? ""
        lineHeight = try container.decodeIfPresent(Double.self, forKey: .lineHeight) ?? 1.7
        contentWidth = try container.decodeIfPresent(Double.self, forKey: .contentWidth) ?? 800.0
        codeHighlight = try container.decodeIfPresent(Bool.self, forKey: .codeHighlight) ?? true
        autoCheckUpdates = try container.decodeIfPresent(Bool.self, forKey: .autoCheckUpdates) ?? true
    }
}

struct DocumentMeta: Codable, Equatable {
    var id: String = ""
    var path: String = ""
    var title: String = ""
    var size: UInt64 = 0
    var modifiedAt: UInt64 = 0
    var contentHash: String = ""
}

struct RecentFile: Codable, Equatable, Identifiable {
    var documentId: String
    var path: String
    var title: String
    var lastOpenedAt: UInt64
    var pinned: Bool

    var id: String { documentId }
}

struct RecentFiles: Codable, Equatable {
    var entries: [RecentFile] = []
}

struct ReadingProgress: Codable, Equatable {
    var documentId: String
    var anchor: String?
    var scrollTop: Double = 0
    var progressPercent: Double = 0
    var fileHash: String = ""
    var updatedAt: UInt64 = 0
}

struct ReadingProgressList: Codable, Equatable {
    var entries: [ReadingProgress] = []
}

struct Bookmark: Codable, Equatable, Identifiable {
    var id: String = ""
    var documentId: String
    var anchor: String?
    var progressPercent: Double = 0
    var title: String = ""
    var createdAt: UInt64 = 0
}

struct Bookmarks: Codable, Equatable {
    var items: [Bookmark] = []
}

struct SearchMatch: Codable, Equatable {
    var blockIndex: Int
    var start: Int
    var end: Int
}

enum SidebarTab: String, CaseIterable {
    case toc
    case bookmarks
    case recent

    var label: String {
        switch self {
        case .toc: return tr("目录")
        case .bookmarks: return tr("书签")
        case .recent: return tr("最近")
        }
    }
}

struct RestoreRequest: Equatable {
    let id = UUID()
    let anchor: String?
    let percent: Double
}

struct ScrollTarget: Equatable {
    let id = UUID()
    let blockIndex: Int
    var anchor: JumpAnchor = .top
}

enum JumpAnchor: Equatable {
    case top
    case center
}

struct UpdateInfo: Codable, Equatable {
    var currentVersion: String
    var latestVersion: String
    var hasUpdate: Bool
    var releaseName: String
    var releaseNotes: String
    var releaseUrl: String
    var publishedAt: String
    var platform: String
    var assetName: String?
    var downloadUrl: String?
    var assetSize: UInt64?
    var assetSha256: String?
}

struct UpdateDownloadStatus: Codable, Equatable {
    var state: String
    var downloaded: UInt64
    var total: UInt64?
    var destination: String
    var error: String?
}

func nowMillis() -> UInt64 {
    UInt64(Date().timeIntervalSince1970 * 1000.0)
}

func makeJSONDecoder() -> JSONDecoder {
    let decoder = JSONDecoder()
    decoder.keyDecodingStrategy = .convertFromSnakeCase
    return decoder
}

func makeJSONEncoder() -> JSONEncoder {
    let encoder = JSONEncoder()
    encoder.keyEncodingStrategy = .convertToSnakeCase
    return encoder
}

func formatByteCount(_ bytes: UInt64) -> String {
    let value = Double(bytes)
    if value >= 1024 * 1024 {
        return String(format: "%.1f MB", value / (1024 * 1024))
    }
    if value >= 1024 {
        return String(format: "%.1f KB", value / 1024)
    }
    return "\(bytes) B"
}

func formatRelativeTime(_ millis: UInt64) -> String {
    let now = Date().timeIntervalSince1970 * 1000.0
    let diff = max(0, now - Double(millis))
    if diff < 60_000 { return tr("刚刚") }
    if diff < 3_600_000 { return tr("%d 分钟前", Int(diff / 60_000)) }
    if diff < 86_400_000 { return tr("%d 小时前", Int(diff / 3_600_000)) }
    if diff < 7 * 86_400_000 { return tr("%d 天前", Int(diff / 86_400_000)) }
    let formatter = DateFormatter()
    formatter.locale = Locale(identifier: AppLanguage.isEnglish ? "en_US" : "zh_CN")
    formatter.dateFormat = tr("yyyy年M月d日")
    return formatter.string(from: Date(timeIntervalSince1970: Double(millis) / 1000.0))
}

func utf8Slice(_ text: String, start: Int, end: Int) -> String {
    let bytes = Array(text.utf8)
    guard !bytes.isEmpty, start >= 0, end >= start, start < bytes.count else { return "" }
    var lower = min(start, bytes.count)
    var upper = min(end, bytes.count)
    // 搜索返回的是完整字符的字节边界，但截取上下文时 start/end 可能落在
    // 中文或其他多字节字符中间；此时返回空字符串会导致结果摘要只剩“…” 。
    while lower < upper, (bytes[lower] & 0xC0) == 0x80 { lower += 1 }
    while upper > lower, upper < bytes.count, (bytes[upper] & 0xC0) == 0x80 { upper -= 1 }
    guard lower < upper else { return "" }
    let data = Data(bytes[lower..<upper])
    return String(data: data, encoding: .utf8) ?? ""
}

extension Array where Element == Inline {
    var visibleText: String { plainText }
}

extension Block {
    func plainText() -> String {
        switch self {
        case .heading(_, _, let inlines):
            return inlines.plainText
        case .paragraph(let inlines):
            return inlines.plainText
        case .codeBlock(_, let code):
            return code
        case .list(_, _, let items):
            return items.map { $0.blocks.map { $0.plainText() }.joined(separator: "\n") }.joined(separator: "\n")
        case .blockQuote(let blocks):
            return blocks.map { $0.plainText() }.joined(separator: "\n")
        case .table(_, let header, let rows):
            // 与 Rust `block_plain_text` 的搜索文本保持一致，否则表格单元格里的
            // 命中偏移会错位，摘要显示的上下文也会不对。
            let head = header.map { $0.plainText }.joined(separator: "\t")
            let body = rows.map { row in row.map { $0.plainText }.joined(separator: "\t") }.joined(separator: "\n")
            return head + "\n" + body
        case .html(let html):
            return html
        case .rule:
            return ""
        }
    }
}
