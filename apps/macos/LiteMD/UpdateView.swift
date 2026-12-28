import AppKit
import SwiftUI

struct UpdateSheetHost: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Color.clear
            .frame(width: 0, height: 0)
            .sheet(isPresented: $model.updatePresented) {
                UpdateSheetView()
                    .environmentObject(model)
            }
    }
}

struct UpdateSheetView: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.colorScheme) private var colorScheme

    private var palette: LitePalette {
        LitePalette.make(dark: model.prefs.theme.resolvedDark(system: colorScheme))
    }

    var body: some View {
        Group {
            if let info = model.availableUpdate {
                content(info)
            } else {
                EmptyView()
            }
        }
    }

    private func content(_ info: UpdateInfo) -> some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 12) {
                Image(systemName: "arrow.down.circle.fill")
                    .font(.system(size: 28, weight: .semibold))
                    .foregroundColor(palette.primary)
                VStack(alignment: .leading, spacing: 3) {
                    Text(tr("发现新版本 LiteMD %@", info.latestVersion))
                        .font(LiteFonts.sans(18, weight: .semibold))
                        .foregroundColor(palette.text)
                    Text(tr("当前版本：%@", info.currentVersion))
                        .font(LiteFonts.sans(12))
                        .foregroundColor(palette.muted)
                }
            }
            Rectangle()
                .fill(palette.lineSubtle)
                .frame(height: 1)
            Text(tr("更新内容"))
                .font(LiteFonts.sans(12, weight: .semibold))
                .foregroundColor(palette.muted)
            ScrollView {
                Text(releaseNotes(info))
                    .font(LiteFonts.sans(13))
                    .foregroundColor(palette.text)
                    .lineSpacing(4)
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .frame(maxHeight: 260)
            .padding(12)
            .background(palette.surface2)
            .clipShape(RoundedRectangle(cornerRadius: 10))
            .overlay(
                RoundedRectangle(cornerRadius: 10)
                    .stroke(palette.lineSubtle, lineWidth: 1)
            )

            if model.updateDownloading {
                VStack(alignment: .leading, spacing: 7) {
                    if let progress = model.updateDownloadProgress {
                        ProgressView(value: max(0, min(1, progress)))
                            .progressViewStyle(.linear)
                            .tint(palette.primary)
                        Text(tr("正在下载更新… %d%%", Int((progress * 100).rounded())))
                            .font(LiteFonts.sans(12))
                            .foregroundColor(palette.muted)
                    } else {
                        ProgressView()
                            .progressViewStyle(.linear)
                            .tint(palette.primary)
                        Text(tr("正在下载更新…"))
                            .font(LiteFonts.sans(12))
                            .foregroundColor(palette.muted)
                    }
                }
            }

            HStack(spacing: 10) {
                Spacer()
                if model.updateDownloading {
                    Text(tr("下载完成后将自动打开安装程序"))
                        .font(LiteFonts.sans(11))
                        .foregroundColor(palette.muted)
                } else {
                    Button(tr("稍后")) {
                        model.closeUpdateSheet()
                    }
                    .buttonStyle(.plain)
                    .font(LiteFonts.sans(12))
                    .foregroundColor(palette.muted)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)

                    Button(info.downloadUrl == nil ? tr("打开发布页") : tr("下载并安装")) {
                        if info.downloadUrl == nil {
                            model.openReleasePage(info)
                        } else {
                            model.downloadAndOpenUpdate(info)
                        }
                    }
                    .buttonStyle(.plain)
                    .font(LiteFonts.sans(12, weight: .semibold))
                    .foregroundColor(palette.primaryInk)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 8)
                    .background(palette.primary)
                    .clipShape(RoundedRectangle(cornerRadius: 8))
                }
            }
        }
        .padding(24)
        .frame(width: 560)
        .background(palette.surface)
    }

    private func releaseNotes(_ info: UpdateInfo) -> String {
        let notes = info.releaseNotes.trimmingCharacters(in: .whitespacesAndNewlines)
        return notes.isEmpty ? tr("此次发布没有附加说明。") : notes
    }
}
