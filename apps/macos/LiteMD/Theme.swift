import SwiftUI

struct LitePalette {
    let bg: Color
    let surface: Color
    let surface2: Color
    let text: Color
    let muted: Color
    let line: Color
    let lineSubtle: Color
    let primary: Color
    let primaryStrong: Color
    let primaryInk: Color
    let primarySoft: Color
    let accent: Color
    let success: Color
    let danger: Color
    let readingPaper: Color
    let readingInk: Color
    let readingMuted: Color
    let readingRule: Color
    let hero: Color
    let heroInk: Color
    let heroMuted: Color
    let heroLine: Color
    let heroAccent: Color

    static func make(dark: Bool) -> LitePalette {
        if dark {
            return LitePalette(
                bg: Color(hex: 0x171511),
                surface: Color(hex: 0x201D18),
                surface2: Color(hex: 0x2A261F),
                text: Color(hex: 0xF1EBE0),
                muted: Color(hex: 0xABA193),
                line: Color(hex: 0x3E382E),
                lineSubtle: Color.white.opacity(0.08),
                primary: Color(hex: 0xE0785C),
                primaryStrong: Color(hex: 0xF2A083),
                primaryInk: Color(hex: 0x1E130E),
                primarySoft: Color(hex: 0xE0785C).opacity(0.18),
                accent: Color(hex: 0x8AB4C2),
                success: Color(hex: 0x86B18F),
                danger: Color(hex: 0xE27D6E),
                readingPaper: Color(hex: 0x1B1813),
                readingInk: Color(hex: 0xEDE7DB),
                readingMuted: Color(hex: 0xA59C8D),
                readingRule: Color(hex: 0x3A342A),
                hero: Color(hex: 0x26221C),
                heroInk: Color(hex: 0xF7F1E5),
                heroMuted: Color(hex: 0xB9AE9D),
                heroLine: Color(hex: 0x453D31),
                heroAccent: Color(hex: 0xE0785C)
            )
        }
        return LitePalette(
            bg: Color(hex: 0xF3F0E9),
            surface: Color(hex: 0xFBF9F4),
            surface2: Color(hex: 0xEAE5DA),
            text: Color(hex: 0x23211D),
            muted: Color(hex: 0x625A4E),
            line: Color(hex: 0xD8D0C1),
            lineSubtle: Color(hex: 0x23211D).opacity(0.11),
            primary: Color(hex: 0xB0442C),
            primaryStrong: Color(hex: 0x8E3522),
            primaryInk: Color(hex: 0xFFF7F0),
            primarySoft: Color(hex: 0xB0442C).opacity(0.13),
            accent: Color(hex: 0x2F5D6F),
            success: Color(hex: 0x3C6A48),
            danger: Color(hex: 0xA63B2E),
            readingPaper: Color(hex: 0xFBF9F4),
            readingInk: Color(hex: 0x26231E),
            readingMuted: Color(hex: 0x72695C),
            readingRule: Color(hex: 0xE3DCCD),
            hero: Color(hex: 0x26221C),
            heroInk: Color(hex: 0xF7F1E5),
            heroMuted: Color(hex: 0xB9AE9D),
            heroLine: Color(hex: 0x453D31),
            heroAccent: Color(hex: 0xE0785C)
        )
    }
}

extension Color {
    init(hex: UInt32) {
        self.init(
            .sRGB,
            red: Double((hex >> 16) & 0xFF) / 255.0,
            green: Double((hex >> 8) & 0xFF) / 255.0,
            blue: Double(hex & 0xFF) / 255.0,
            opacity: 1.0
        )
    }
}

struct LitePressStyle: ButtonStyle {
    var scale: CGFloat = 0.97
    var pressedOpacity: Double = 0.72

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? scale : 1)
            .opacity(configuration.isPressed ? pressedOpacity : 1)
            .animation(.easeOut(duration: 0.1), value: configuration.isPressed)
    }
}

enum LiteFonts {
    static func serif(_ size: CGFloat, weight: Font.Weight = .regular) -> Font {
        .custom("Songti SC", size: size).weight(weight)
    }

    static func sans(_ size: CGFloat, weight: Font.Weight = .regular) -> Font {
        .system(size: size, weight: weight)
    }

    static func mono(_ size: CGFloat, weight: Font.Weight = .regular) -> Font {
        .system(size: size, weight: weight, design: .monospaced)
    }
}
