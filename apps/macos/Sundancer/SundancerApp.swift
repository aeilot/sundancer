import SwiftUI

@main
struct SundancerApp: App {
    @State private var workspace = Workspace()
    @AppStorage("language") private var language = AppLanguage.system
    @AppStorage("appearance") private var appearance = Appearance.system

    var body: some Scene {
        Window("Sundancer", id: "workspace") {
            WorkspaceView(workspace: workspace)
                .id(language)
                .environment(\.locale, language.locale)
                .preferredColorScheme(appearance.scheme)
        }
        .defaultSize(width: 864, height: 680)
        .windowToolbarStyle(.unified(showsTitle: false))
        .commands {
            WorkspaceCommands(workspace: workspace, language: language)
        }

        Settings {
            SettingsView(workspace: workspace)
                .id(language)
                .environment(\.locale, language.locale)
                .preferredColorScheme(appearance.scheme)
        }
    }
}

private extension Appearance {
    var scheme: ColorScheme? {
        switch self {
        case .system: nil
        case .light: .light
        case .dark: .dark
        }
    }
}

private struct WorkspaceCommands: Commands {
    let workspace: Workspace
    let language: AppLanguage
    @Environment(\.openWindow) private var openWindow

    var body: some Commands {
        CommandGroup(replacing: .newItem) {
            Button(L("New task")) {
                openWindow(id: "workspace")
                workspace.startTask()
            }.keyboardShortcut("n").disabled(workspace.draft != nil)
            Button(L("New session")) {
                openWindow(id: "workspace")
                workspace.openSession()
            }
            .keyboardShortcut("n", modifiers: [.command, .shift])
            .disabled(workspace.draft != nil)
        }
        CommandGroup(after: .toolbar) {
            ForEach(Array(WorkspaceTab.allCases.enumerated()), id: \.element) { index, tab in
                Button(tab.title) {
                    openWindow(id: "workspace")
                    workspace.section = tab
                }
                .keyboardShortcut(KeyEquivalent(Character(String(index + 1))))
            }
            Divider()
            Button(L("Search")) {
                workspace.desktop.showSearch.toggle()
                if !workspace.desktop.showSearch { workspace.desktop.search = "" }
            }
            .disabled(workspace.section == .machines || workspace.currentThread != nil && workspace.section == .sessions)
            .keyboardShortcut("f")
            Button(L("Activity")) { workspace.desktop.panel = .activity }
                .keyboardShortcut("a", modifiers: [.command, .shift])
            Button(L("Refresh devices")) { Task { await workspace.refresh() } }
                .keyboardShortcut("r")
        }
    }
}

private struct WorkspaceView: View {
    @Bindable var workspace: Workspace
    @Environment(\.scenePhase) private var phase
    @Environment(\.openSettings) private var openSettings
    @FocusState private var focused: Bool

    var body: some View {
        @Bindable var desktop = workspace.desktop
        VStack(spacing: 0) {
            if let error = workspace.error {
                HStack {
                    Image(systemName: "exclamationmark.triangle")
                    Text(error).lineLimit(3).textSelection(.enabled)
                    Spacer()
                    IconButton(L("Close"), icon: "xmark") { workspace.error = nil }
                }
                .padding(.horizontal, 24).padding(.vertical, 6)
                .background(Color.sun.opacity(0.07))
            }
            if desktop.showSearch && workspace.section != .machines {
                SearchField(desktop: desktop)
            }
            switch workspace.section {
            case .jobs:
                TasksPage(workspace: workspace)
            case .machines:
                DevicesPage(workspace: workspace)
            case .sessions:
                SessionsPage(workspace: workspace)
            }
            if workspace.section != .machines {
                Composer(workspace: workspace, focused: $focused)
            }
        }
        .frame(minWidth: 644, minHeight: 480)
        .background(Color.canvas.ignoresSafeArea())
        .toolbarBackground(.hidden, for: .windowToolbar)
        .toolbar {
            if workspace.section == .sessions, workspace.currentThread != nil {
                ToolbarItem(placement: .navigation) {
                    Button { workspace.conversationID = nil } label: {
                        Label(L("All sessions"), systemImage: "chevron.left")
                    }
                    .labelStyle(.iconOnly)
                    .disabled(workspace.draft?.threadID != nil)
                    .keyboardShortcut("[", modifiers: .command)
                    .help(L("All sessions") + "  ⌘[")
                }
            }
            ToolbarItem(placement: .principal) {
                NavigationTabs(selection: $workspace.section)
            }
            ToolbarItemGroup(placement: .primaryAction) {
                if workspace.section == .jobs || (workspace.section == .sessions && workspace.currentThread == nil) {
                    Button {
                        desktop.showSearch.toggle()
                        if !desktop.showSearch { desktop.search = "" }
                    } label: {
                        Label(L("Search"), systemImage: "magnifyingglass")
                    }
                    .help(L("Search") + "  ⌘F")
                }
                if workspace.section == .machines {
                    Button { Task { await workspace.refresh() } } label: {
                        Label(L("Refresh devices"), systemImage: "arrow.clockwise")
                    }
                    .disabled(workspace.loading)
                    .help(L("Refresh devices"))
                } else if workspace.section == .sessions {
                    Button { workspace.openSession() } label: {
                        Label(L("New session"), systemImage: "square.and.pencil")
                    }
                    .disabled(workspace.draft != nil)
                    .help(L("New session"))
                }
                Button {
                    workspace.pauseAutomatic()
                    workspace.desktop.settingsAgent = workspace.planner
                    openSettings()
                } label: {
                    Label(L("Settings"), systemImage: "gearshape")
                }
                .help(L("Settings"))
            }
        }
        .sheet(item: $desktop.panel) { panel in
            switch panel {
            case .activity: ActivityView(workspace: workspace)
            case .files(let device): SharedFilesView(workspace: workspace, machine: device)
            case .doctor(let device): DoctorView(workspace: workspace, machine: device)
            }
        }
        .task {
            focused = workspace.section != .machines
            async let settings: Void = workspace.desktop.refresh()
            await workspace.refresh()
            await settings
        }
        .onChange(of: workspace.section) { _, section in
            desktop.search = ""
            desktop.showSearch = false
            focused = section != .machines
            workspace.pauseAutomatic()
            if section == .machines { Task { await workspace.refresh() } }
        }
        .onChange(of: desktop.panel) { if desktop.panel != nil { workspace.pauseAutomatic() } }
        .onChange(of: desktop.showSearch) { _, visible in
            focused = !visible && workspace.section != .machines
        }
        .onChange(of: desktop.planner) { workspace.pauseAutomatic() }
        .onChange(of: workspace.mode) { workspace.pauseAutomatic() }
        .onChange(of: workspace.selectedID) { _, id in
            if workspace.draft?.machine.id != id { workspace.pauseAutomatic() }
        }
        .onChange(of: workspace.focusToken) { focused = true }
        .onChange(of: phase) { _, phase in
            if phase == .active {
                Task {
                    await workspace.refresh()
                    await desktop.refresh()
                }
            }
        }
    }
}

private struct NavigationTabs: View {
    @Binding var selection: WorkspaceTab
    @Namespace private var activeTab
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        HStack(spacing: 1) {
            ForEach(Array(WorkspaceTab.allCases.enumerated()), id: \.element) { index, item in
                let selected = item == selection
                Button {
                    withAnimation(reduceMotion ? nil : .snappy(duration: 0.24)) { selection = item }
                } label: {
                    HStack(spacing: 6) {
                        WorkspaceSymbol(tab: item, selected: selected)
                        Text(item.title)
                            .font(.system(size: 13, weight: selected ? .semibold : .medium))
                    }
                    .foregroundStyle(selected ? Color.canvas : Color.secondary)
                    .frame(minWidth: 66, minHeight: 28)
                    .padding(.horizontal, 8)
                    .contentShape(Capsule())
                    .background {
                        if selected {
                            Capsule().fill(Color.selection)
                                .shadow(color: .black.opacity(0.08), radius: 1.5, y: 1)
                                .matchedGeometryEffect(id: "tab", in: activeTab)
                        }
                    }
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(selected ? .isSelected : [])
                .accessibilityLabel(item.title)
                .help(item.title + "  ⌘" + String(index + 1))
            }
        }
        .fixedSize()
        .padding(3)
        .background(Color.primary.opacity(0.05), in: Capsule())
    }
}

private struct SearchField: View {
    @Bindable var desktop: Desktop
    @FocusState private var searching: Bool

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField(L("Search"), text: $desktop.search)
                .textFieldStyle(.plain)
                .focused($searching)
                .onExitCommand { close() }
                .task {
                    await Task.yield()
                    if !Task.isCancelled { searching = true }
                }
            IconButton(L("Close"), icon: "xmark") { close() }
        }.pageWidth(vertical: 4)
    }
    private func close() {
        desktop.search = ""
        desktop.showSearch = false
    }
}

struct IconButton: View {
    let title: String
    let icon: String
    let action: () -> Void
    @State private var hover = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    init(_ title: String, icon: String, action: @escaping () -> Void) {
        self.title = title
        self.icon = icon
        self.action = action
    }

    var body: some View {
        Button(action: action) {
            Image(systemName: icon)
                .contentTransition(reduceMotion ? .identity : .symbolEffect(.replace))
                .animation(reduceMotion ? nil : WorkspaceMotion.feedback, value: icon)
                .font(.system(size: 13, weight: .medium))
                .frame(width: 26, height: 26)
                .contentShape(Rectangle())
                .foregroundStyle(hover ? Color.primary : Color.secondary)
                .background(.primary.opacity(hover ? 0.065 : 0), in: RoundedRectangle(cornerRadius: 7))
        }
        .buttonStyle(.plain)
        .onHover { inside in withAnimation(WorkspaceMotion.feedback) { hover = inside } }
        .help(title)
        .accessibilityLabel(title)
    }
}

struct CopyButton: View {
    let text: String
    var title: String = L("Copy")
    var showTitle = false
    @State private var copied = false
    @State private var resetFeedback: Task<Void, Never>?

    var body: some View {
        if showTitle {
            Button(copied ? L("Copied") : title, action: copy)
                .buttonStyle(.borderless).foregroundStyle(.secondary).fixedSize()
        } else {
            IconButton(copied ? L("Copied") : title, icon: copied ? "checkmark" : "doc.on.doc", action: copy)
        }
    }

    private func copy() {
        NSPasteboard.general.clearContents()
        copied = NSPasteboard.general.setString(text, forType: .string)
        resetFeedback?.cancel()
        resetFeedback = Task {
            try? await Task.sleep(for: .seconds(1.5))
            if !Task.isCancelled { copied = false }
        }
    }
}

extension Color {
    private static func adaptive(_ light: Int, _ dark: Int) -> Color {
        Color(nsColor: NSColor(name: nil) { appearance in
            let rgb = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light
            return NSColor(srgbRed: CGFloat((rgb >> 16) & 255) / 255,
                           green: CGFloat((rgb >> 8) & 255) / 255,
                           blue: CGFloat(rgb & 255) / 255, alpha: 1)
        })
    }
    static let canvas = adaptive(0xFBFBFA, 0x1E1E20)
    static let surface = adaptive(0xFFFFFF, 0x29292C)
    static let selection = adaptive(0x303031, 0xF1F1F0)
    static let composer = adaptive(0xFFFFFF, 0x313135)
    static let code = adaptive(0xF0F0EE, 0x2B2B2E)
    static let sun = adaptive(0xBD5119, 0xFF995F)
    static let success = adaptive(0x207653, 0x6ED7A0)

}

extension View {
    func pageWidth(vertical: CGFloat = 16) -> some View {
        frame(maxWidth: 736)
            .padding(.horizontal, 32)
            .padding(.vertical, vertical)
            .frame(maxWidth: .infinity)
    }

    func card() -> some View {
        padding(18)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.surface, in: RoundedRectangle(cornerRadius: 16))
            .overlay { RoundedRectangle(cornerRadius: 16).strokeBorder(.primary.opacity(0.075), lineWidth: 0.8) }
    }

    func codeBlock() -> some View {
        font(.system(size: 12.5, design: .monospaced))
            .lineSpacing(2)
            .textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(12)
            .background(Color.code, in: RoundedRectangle(cornerRadius: 10))
    }

    func quietMenu() -> some View {
        menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize(horizontal: true, vertical: false)
            .buttonStyle(.plain)
            .tint(.primary)
    }
}
