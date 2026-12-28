import AppKit
import SwiftUI

@main
struct LiteMDApp: App {
    @StateObject private var model = AppModel()

    var body: some Scene {
        Window("LiteMD", id: "main") {
            ContentView()
                .environmentObject(model)
        }
        .defaultSize(width: 1280, height: 800)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button(tr("打开文件…")) {
                    model.openPanel()
                }
                .keyboardShortcut("o", modifiers: .command)
                Button(tr("在访达中显示当前文件")) {
                    model.revealCurrentDocument()
                }
                .keyboardShortcut("r", modifiers: [.command, .shift])
                .disabled(!model.hasDocument)
            }
            CommandGroup(replacing: .appSettings) {
                Button(tr("设置…")) {
                    model.settingsPresented = true
                }
                .keyboardShortcut(",", modifiers: .command)
            }
            CommandMenu(tr("阅读")) {
                Button(tr("显示或隐藏目录")) {
                    model.toggleSidebar()
                }
                .keyboardShortcut("\\", modifiers: .command)
                Divider()
                Button(tr("查找…")) {
                    if !model.searchVisible {
                        model.toggleSearch()
                    }
                }
                .keyboardShortcut("f", modifiers: .command)
                Button(tr("添加书签")) {
                    model.addBookmark()
                }
                .keyboardShortcut("d", modifiers: .command)
                Divider()
                Button(tr("切换主题")) {
                    model.toggleTheme()
                }
                .keyboardShortcut("t", modifiers: [.command, .shift])
                Divider()
                Button(tr("切换全屏")) {
                    NSApp.keyWindow?.toggleFullScreen(nil)
                }
            }
        }
    }
}
