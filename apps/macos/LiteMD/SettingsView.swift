import AppKit
import SwiftUI

final class SettingsState: ObservableObject {
    @Published var selectedSection = "appearance"
}

struct SettingsView: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme
    @StateObject private var state = SettingsState()

    private var selectedSection: String {
        get { state.selectedSection }
        nonmutating set { state.selectedSection = newValue }
    }

    var body: some View {
        let palette = LitePalette.make(dark: model.prefs.theme.resolvedDark(system: colorScheme))
        ScrollViewReader { proxy in
            HStack(spacing: 0) {
                settingsSidebar(palette: palette, proxy: proxy)
                    .frame(width: 220)
                    .background(palette.bg)
                Rectangle().fill(palette.lineSubtle).frame(width: 1)
                VStack(spacing: 0) {
                    HStack {
                        Text(sectionTitle)
                            .font(LiteFonts.sans(12, weight: .medium))
                            .foregroundColor(palette.muted)
                        Spacer()
                        Button(tr("完成")) {
                            dismiss()
                        }
                        .buttonStyle(.plain)
                        .font(LiteFonts.sans(12, weight: .medium))
                        .foregroundColor(palette.primaryStrong)
                        .padding(.horizontal, 12)
                        .frame(height: 28)
                        .background(palette.primarySoft)
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                    }
                    .padding(.horizontal, 28)
                    .frame(height: 44)
                    .overlay(alignment: .bottom) {
                        Rectangle().fill(palette.lineSubtle).frame(height: 1)
                    }
                    ScrollView {
                        VStack(alignment: .leading, spacing: 22) {
                            VStack(alignment: .leading, spacing: 6) {
                                Text(tr("设置"))
                                    .font(LiteFonts.serif(28, weight: .semibold))
                                    .foregroundColor(palette.text)
                                Text(tr("让页面适合你，然后忘掉这些设置。"))
                                    .font(LiteFonts.sans(11.5))
                                    .foregroundColor(palette.muted)
                            }
                            .padding(.top, 20)

                            appearanceSection(palette: palette)
                                .id("appearance")
                            readingSection(palette: palette)
                                .id("reading")
                            generalSection(palette: palette)
                                .id("general")
                            aboutSection(palette: palette)
                                .id("about")
                        }
                        .padding(.horizontal, 28)
                        .padding(.bottom, 28)
                        .frame(maxWidth: 720, alignment: .leading)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(palette.readingPaper)
            }
        }
        .frame(minWidth: 860, idealWidth: 920, minHeight: 600, idealHeight: 660)
        .preferredColorScheme(model.prefs.theme.colorScheme)
    }

    private var sectionTitle: String {
        switch selectedSection {
        case "appearance": return tr("外观")
        case "reading": return tr("阅读")
        case "general": return tr("通用")
        default: return tr("关于")
        }
    }

    private func settingsSidebar(palette: LitePalette, proxy: ScrollViewProxy) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(tr("设置"))
                .font(LiteFonts.serif(15, weight: .semibold))
                .foregroundColor(palette.text)
                .padding(.horizontal, 16)
                .padding(.top, 20)
                .padding(.bottom, 14)
            navButton(id: "appearance", label: tr("外观"), icon: "sun.max", palette: palette, proxy: proxy)
            navButton(id: "reading", label: tr("阅读"), icon: "book", palette: palette, proxy: proxy)
            navButton(id: "general", label: tr("通用"), icon: "gearshape", palette: palette, proxy: proxy)
            navButton(id: "about", label: tr("关于"), icon: "info.circle", palette: palette, proxy: proxy)
            Spacer()
            Text("LiteMD 0.1.0")
                .font(LiteFonts.mono(10))
                .foregroundColor(palette.muted)
                .padding(16)
        }
    }

    private func navButton(id: String, label: String, icon: String, palette: LitePalette, proxy: ScrollViewProxy) -> some View {
        let active = selectedSection == id
        return Button {
            selectedSection = id
            withAnimation(.easeInOut(duration: 0.18)) {
                proxy.scrollTo(id, anchor: .top)
            }
        } label: {
            HStack(spacing: 9) {
                Image(systemName: icon)
                    .font(.system(size: 12))
                    .frame(width: 16)
                Text(label)
                    .font(LiteFonts.sans(12, weight: active ? .semibold : .regular))
                Spacer()
            }
            .foregroundColor(active ? palette.primaryStrong : palette.text)
            .padding(.horizontal, 16)
            .frame(height: 34)
            .background(active ? palette.primarySoft : Color.clear)
            .clipShape(RoundedRectangle(cornerRadius: 7))
            .padding(.horizontal, 8)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func sectionLabel(_ text: String, palette: LitePalette) -> some View {
        Text(text)
            .font(LiteFonts.sans(10.5, weight: .medium))
            .foregroundColor(palette.muted)
            .tracking(0.8)
            .padding(.horizontal, 2)
            .padding(.bottom, 6)
    }

    private func card<Content: View>(palette: LitePalette, @ViewBuilder _ content: () -> Content) -> some View {
        VStack(spacing: 0) {
            content()
        }
        .background(palette.surface)
        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .stroke(palette.lineSubtle, lineWidth: 1)
        )
    }

    private func rowDivider(_ palette: LitePalette) -> some View {
        Rectangle()
            .fill(palette.lineSubtle)
            .frame(height: 1)
            .padding(.leading, 16)
    }

    private func settingRow<Accessory: View>(
        title: String,
        subtitle: String,
        palette: LitePalette,
        @ViewBuilder accessory: () -> Accessory
    ) -> some View {
        HStack(alignment: .center, spacing: 16) {
            VStack(alignment: .leading, spacing: 4) {
                Text(title)
                    .font(LiteFonts.sans(13, weight: .medium))
                    .foregroundColor(palette.text)
                Text(subtitle)
                    .font(LiteFonts.sans(10.5))
                    .foregroundColor(palette.muted)
                    .lineSpacing(2)
            }
            Spacer(minLength: 12)
            accessory()
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 11)
        .frame(minHeight: 52)
    }

    private func binding<T>(_ keyPath: WritableKeyPath<Preferences, T>) -> Binding<T> {
        Binding(
            get: { model.prefs[keyPath: keyPath] },
            set: { newValue in
                model.updatePrefs { $0[keyPath: keyPath] = newValue }
            }
        )
    }

    // MARK: - Appearance

    private func appearanceSection(palette: LitePalette) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            sectionLabel(tr("外观"), palette: palette)
            card(palette: palette) {
                settingRow(title: tr("主题"), subtitle: tr("浅色、深色，或跟随系统的外观"), palette: palette) {
                    segmented(
                        items: ThemePreference.allCases.map { ($0, $0.label) },
                        selection: binding(\.theme),
                        palette: palette
                    )
                }
                rowDivider(palette)
                settingRow(title: tr("界面语言"), subtitle: tr("选择界面语言"), palette: palette) {
                    segmented(
                        items: LanguagePreference.allCases.map { ($0, $0.label) },
                        selection: binding(\.language),
                        palette: palette
                    )
                }
            }
        }
    }

    private func segmented<T: Hashable>(items: [(T, String)], selection: Binding<T>, palette: LitePalette) -> some View {
        HStack(spacing: 0) {
            ForEach(Array(items.enumerated()), id: \.offset) { _, pair in
                let selected = selection.wrappedValue == pair.0
                Button {
                    selection.wrappedValue = pair.0
                } label: {
                    Text(pair.1)
                        .font(LiteFonts.sans(11.5, weight: selected ? .semibold : .regular))
                        .foregroundColor(selected ? palette.primaryStrong : palette.muted)
                        .padding(.horizontal, 11)
                        .frame(height: 26)
                        .background(selected ? palette.primarySoft : Color.clear)
                        .clipShape(RoundedRectangle(cornerRadius: 5))
                }
                .buttonStyle(.plain)
            }
        }
        .padding(2)
        .background(palette.surface2)
        .clipShape(RoundedRectangle(cornerRadius: 7))
    }

    // MARK: - Reading

    private func readingSection(palette: LitePalette) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            sectionLabel(tr("阅读"), palette: palette)
            card(palette: palette) {
                settingRow(title: tr("正文字体"), subtitle: tr("标题层级不随字体变化"), palette: palette) {
                    fontPicker(palette: palette)
                }
                rowDivider(palette)
                settingRow(title: tr("字号"), subtitle: tr("正文与界面文字同步缩放"), palette: palette) {
                    HStack(spacing: 8) {
                        stepButton("minus", palette: palette, enabled: model.prefs.fontSize > 12) {
                            model.updatePrefs { $0.fontSize = max(12, min(28, $0.fontSize - 1)) }
                        }
                        Text("\(Int(model.prefs.fontSize.rounded())) px")
                            .font(LiteFonts.mono(11.5))
                            .foregroundColor(palette.text)
                            .frame(width: 48)
                        stepButton("plus", palette: palette, enabled: model.prefs.fontSize < 28) {
                            model.updatePrefs { $0.fontSize = max(12, min(28, $0.fontSize + 1)) }
                        }
                    }
                }
                rowDivider(palette)
                settingRow(title: tr("行距"), subtitle: tr("段内行与行的距离"), palette: palette) {
                    HStack(spacing: 10) {
                        Slider(value: binding(\.lineHeight), in: 1.4...2.2, step: 0.05)
                            .tint(palette.primary)
                            .frame(width: 150)
                        Text(String(format: "%.2f", model.prefs.lineHeight))
                            .font(LiteFonts.mono(11))
                            .foregroundColor(palette.text)
                            .frame(width: 38, alignment: .trailing)
                    }
                }
                rowDivider(palette)
                settingRow(title: tr("内容宽度"), subtitle: tr("正文最大宽度；窗口更宽时，文字保持自己的呼吸"), palette: palette) {
                    HStack(spacing: 10) {
                        Slider(value: binding(\.contentWidth), in: 600...1200, step: 50)
                            .tint(palette.primary)
                            .frame(width: 150)
                        Text("\(Int(model.prefs.contentWidth.rounded()))")
                            .font(LiteFonts.mono(11))
                            .foregroundColor(palette.text)
                            .frame(width: 38, alignment: .trailing)
                    }
                }
                rowDivider(palette)
                settingRow(title: tr("代码高亮"), subtitle: tr("关闭后代码块保持等宽与缩进，只显示正文色"), palette: palette) {
                    Toggle("", isOn: binding(\.codeHighlight))
                        .labelsHidden()
                        .toggleStyle(.switch)
                        .tint(palette.primary)
                        .controlSize(.small)
                }
            }
        }
    }

    private func fontPicker(palette: LitePalette) -> some View {
        let options: [(String, String)] = [
            ("serif", tr("宋体")),
            ("yahei", tr("雅黑")),
            ("sans", tr("黑体")),
            ("mono", tr("等宽")),
        ]
        let selected = model.prefs.fontFamily.isEmpty ? "serif" : model.prefs.fontFamily
        return HStack(spacing: 6) {
            ForEach(options, id: \.0) { value, label in
                let active = selected == value
                Button {
                    model.updatePrefs { $0.fontFamily = value }
                } label: {
                    Text(label)
                        .font(LiteFonts.sans(11, weight: active ? .semibold : .regular))
                        .foregroundColor(active ? palette.primaryStrong : palette.muted)
                        .padding(.horizontal, 9)
                        .frame(height: 28)
                        .background(active ? palette.surface : Color.clear)
                        .overlay(
                            RoundedRectangle(cornerRadius: 6)
                                .stroke(active ? palette.primaryStrong : palette.lineSubtle, lineWidth: 1)
                        )
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                }
                .buttonStyle(.plain)
            }
        }
    }

    private func stepButton(_ systemName: String, palette: LitePalette, enabled: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: systemName)
                .font(.system(size: 10, weight: .semibold))
                .foregroundColor(enabled ? palette.text : palette.muted.opacity(0.4))
                .frame(width: 26, height: 26)
                .background(palette.surface2)
                .clipShape(RoundedRectangle(cornerRadius: 6))
                .overlay(RoundedRectangle(cornerRadius: 6).stroke(palette.lineSubtle, lineWidth: 1))
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
    }

    // MARK: - General

    private func generalSection(palette: LitePalette) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            sectionLabel(tr("通用"), palette: palette)
            card(palette: palette) {
                settingRow(
                    title: tr("自动检查更新"),
                    subtitle: tr("启动后每天最多检查一次"),
                    palette: palette
                ) {
                    Toggle("", isOn: Binding(
                        get: { model.prefs.autoCheckUpdates },
                        set: { value in model.updatePrefs { $0.autoCheckUpdates = value } }
                    ))
                        .labelsHidden()
                        .toggleStyle(.switch)
                        .tint(palette.primary)
                        .controlSize(.small)
                }
                rowDivider(palette)
                settingRow(
                    title: tr("检查更新"),
                    subtitle: model.updateChecking ? tr("正在检查…") : tr("从 GitHub Releases 获取最新版本"),
                    palette: palette
                ) {
                    Button(tr("检查更新")) {
                        model.checkForUpdates(manual: true)
                    }
                    .buttonStyle(.plain)
                    .font(LiteFonts.sans(11.5, weight: .medium))
                    .foregroundColor(palette.primaryStrong)
                    .disabled(model.updateChecking)
                }
            }
        }
    }

    // MARK: - About

    private func aboutSection(palette: LitePalette) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            sectionLabel(tr("关于"), palette: palette)
            card(palette: palette) {
                settingRow(title: "LiteMD", subtitle: tr("安静的 Markdown 阅读器 · 原生 macOS 壳 + Rust 内核"), palette: palette) {
                    Text("0.1.0")
                        .font(LiteFonts.mono(11))
                        .foregroundColor(palette.muted)
                }
                rowDivider(palette)
                settingRow(title: tr("Rust 内核"), subtitle: coreVersion(), palette: palette) {
                    EmptyView()
                }
                rowDivider(palette)
                settingRow(title: tr("数据目录"), subtitle: model.rootPath, palette: palette) {
                    Button(tr("在访达中显示")) {
                        model.revealDataDirectory()
                    }
                    .buttonStyle(.plain)
                    .font(LiteFonts.sans(11.5, weight: .medium))
                    .foregroundColor(palette.primaryStrong)
                }
                rowDivider(palette)
                settingRow(title: tr("许可"), subtitle: tr("MIT License · 本地优先，不读取不需要的东西"), palette: palette) {
                    EmptyView()
                }
            }
        }
    }
}
