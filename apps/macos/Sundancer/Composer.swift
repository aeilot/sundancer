import SwiftUI

struct Composer: View {
    @Bindable var workspace: Workspace
    var focused: FocusState<Bool>.Binding
    @Environment(\.openSettings) private var openSettings
    private enum PickerSection { case mode, model, effort }
    @State private var showingAdd = false
    @State private var showProjects = false
    @State private var showingApproval = false
    @State private var showingMode = false
    @State private var picker: PickerSection = .mode
    @State private var remotePath = ""
    @State private var editingPath = false
    @State private var shortcutIndex = 0
    private var session: Bool { workspace.section == .sessions }
    private var mode: InputMode { session ? .prompt : workspace.mode }
    private var pinned: Bool { session && workspace.currentThread != nil }
    private var destination: Machine? { workspace.promptTarget ?? workspace.selected }
    private var placeholder: String {
        if session { return L("Message %@…", workspace.planner.title) }
        switch mode {
        case .prompt: return L("Ask a question or run a task · / for commands")
        case .shell: return L("Enter a shell command to run directly…")
        case .program: return L("Enter a program name or browse available programs…")
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let draft = workspace.draft, (draft.threadID != nil) != session {
                Button(L("View pending proposal")) {
                    workspace.section = draft.threadID == nil ? .jobs : .sessions
                    workspace.conversationID = draft.threadID
                }.buttonStyle(.link)
            }
            if !matches.isEmpty { shortcuts }
            VStack(alignment: .leading, spacing: 10) {
                if let quote = workspace.quote {
                    HStack(spacing: 8) {
                        Image(systemName: "arrowshape.turn.up.left")
                        Text(quote.text).lineLimit(1).truncationMode(.tail).help(quote.title)
                        Spacer()
                        IconButton(L("Remove quote"), icon: "xmark") { workspace.quote = nil }
                    }
                    .font(.system(size: 12)).foregroundStyle(.secondary)
                    .padding(.leading, 7)
                    .overlay(alignment: .leading) { Rectangle().fill(Color.sun).frame(width: 2) }
                }
                if let device = destination, let path = pinned ? workspace.currentThread?.directory : workspace.folders[device.id],
                   mode != .program {
                    directoryTag(path, device: device)
                }
                editor
                HStack(spacing: 6) {
                    addMenu
                    if mode == .prompt && !session && workspace.draft == nil {
                        if workspace.autoSelect || workspace.mentionedDevices.count > 1 { fleetApproval }
                        else if workspace.quote == nil { approvalMenu }
                        else {
                            Label(L("Manual"), systemImage: "hand.raised").foregroundStyle(.secondary)
                                .help(L("Review proposals that use quoted output."))
                        }
                    }
                    else if mode == .shell {
                        Label(L("Run directly"), systemImage: "bolt").foregroundStyle(Color.sun)
                    }
                    Spacer(minLength: 4)
                    if let device = destination {
                        if workspace.mentionedDevices.count > 1 {
                            Label(L("%@ devices", String(workspace.mentionedDevices.count)), systemImage: "point.3.connected.trianglepath.dotted")
                                .foregroundStyle(.secondary).help(workspace.mentionedDevices.map(\.name).joined(separator: " + "))
                        } else if pinned || workspace.mentionedDevice != nil || workspace.quote != nil {
                            Label(device.name, systemImage: workspace.desktop.icon(for: device).symbol).foregroundStyle(.secondary)
                                .help(pinned || workspace.quote != nil ? L("Run on %@", device.name) : L("Device named in your prompt"))
                        } else {
                            MachineMenu(workspace: workspace, machine: device, allowsRouting: workspace.canRoute) { chosen in
                                workspace.selectedID = chosen.id
                                if !session && workspace.draft == nil { workspace.focus() }
                            }
                        }
                    }
                    modelMenu
                        .disabled(workspace.quote != nil)
                    sendButton
                }
                .font(.system(size: 13))
                .lineLimit(1)
                .padding(.leading, 1)
            }
            .padding(.leading, 11).padding(.trailing, 10)
            .padding(.top, 14).padding(.bottom, 9)
            .background(Color.composer, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: 16, style: .continuous)
                    .strokeBorder(.primary.opacity(focused.wrappedValue ? 0.15 : 0.095), lineWidth: 0.9)
                    .allowsHitTesting(false)
            }
            .shadow(color: .black.opacity(0.035), radius: 2, y: 1)
        }
        .frame(maxWidth: 736)
        .padding(.horizontal, 32)
        .padding(.top, 9)
        .padding(.bottom, 22)
    }

    private var editor: some View {
        TextField(placeholder, text: $workspace.prompt, axis: .vertical)
            .font(.system(size: 15, design: mode == .shell ? .monospaced : .default))
            .textFieldStyle(.plain)
            .lineLimit(1...6)
            .focused(focused)
            .onChange(of: workspace.prompt) { shortcutIndex = 0 }
            .onKeyPress(keys: [.upArrow, .downArrow], phases: [.down, .repeat]) { press in
                guard !hasMarkedText, !matches.isEmpty else { return .ignored }
                let offset = press.key == .upArrow ? -1 : 1
                shortcutIndex = (shortcutIndex + matches.count + offset) % matches.count
                return .handled
            }
            .onKeyPress(.escape) {
                guard !hasMarkedText, !matches.isEmpty else { return .ignored }
                workspace.prompt = ""
                return .handled
            }
            .onKeyPress(keys: [.return], phases: .down) { press in
                guard !hasMarkedText, press.modifiers.isEmpty else { return .ignored }
                if !disabled { submit() }
                return .handled
            }
            .accessibilityLabel(session ? L("Session message") : L("Task prompt"))
            .padding(.horizontal, 5)
            .frame(minHeight: 27, alignment: .topLeading)
    }

    private var hasMarkedText: Bool {
        (NSApp.keyWindow?.firstResponder as? NSTextInputClient)?.hasMarkedText() == true
    }

    private var addMenu: some View {
        Button { showProjects = false; showingAdd = true } label: {
            Image(systemName: "plus")
                .font(.system(size: 16, weight: .medium))
                .foregroundStyle(.primary)
        }
        .buttonStyle(PromptControl(active: showingAdd))
        .accessibilityLabel(L("More actions"))
        .help(L("More actions"))
        .popover(isPresented: $showingAdd, arrowEdge: .top) {
            ChoiceList(choices: addOptions, width: showProjects ? 268 : 238)
                .id(showProjects)
        }
        .popover(isPresented: $editingPath) {
            if let device = destination {
                VStack(alignment: .leading, spacing: 12) {
                    Label(device.name, systemImage: workspace.desktop.icon(for: device).symbol).font(.headline)
                    TextField(L("Absolute path on device"), text: $remotePath)
                        .onSubmit { commitPath(device) }
                    HStack {
                        Spacer()
                        Button(L("Cancel")) { editingPath = false }
                        Button(L("Use directory")) { commitPath(device) }
                            .disabled(!remotePath.hasPrefix("/"))
                            .keyboardShortcut(.defaultAction)
                    }
                }.padding().frame(width: 320)
            }
        }
    }

    private var addOptions: [Choice] {
        let desktop = workspace.desktop
        var choices = [Choice]()
        if !pinned && mode != .program, let machine = destination {
            if machine.local && showProjects {
                return [Choice(L("Back"), "chevron.left") { showProjects = false }] + desktop.projects.map { project in
                    Choice(project.name, "folder", detail: URL(fileURLWithPath: project.path).deletingLastPathComponent().lastPathComponent,
                           selected: workspace.folders[machine.id] == project.path) {
                        showingAdd = false
                        if !session { workspace.selectedID = machine.id }
                        workspace.folders[machine.id] = project.path
                    }
                }
            }
            choices.append(Choice(L("Working directory"), "folder") {
                showingAdd = false
                Task { @MainActor in
                    await Task.yield()
                    chooseDirectory(machine)
                }
            })
            if machine.local && !desktop.projects.isEmpty {
                choices.append(Choice(L("Recent projects"), "clock", opensList: true) { showProjects = true })
            }
        }
        if let device = destination {
            choices.append(Choice(L("Shared files"), "folder.badge.person.crop") {
                showingAdd = false
                desktop.panel = .files(device)
            })
        }
        choices.append(Choice(L("Activity"), "clock.arrow.circlepath") {
            showingAdd = false
            desktop.panel = .activity
        })
        if mode == .prompt && workspace.prompt.isEmpty {
            choices.append(Choice(L("Shortcuts"), "command", detail: "/") {
                showingAdd = false
                workspace.prompt = "/"
                focused.wrappedValue = true
            })
        }
        return choices
    }

    private var fleetApproval: some View {
        let named = workspace.mentionedDevices
        let devices = named.isEmpty ? workspace.trustedMachines : named
        let allowed = devices.filter { workspace.automaticEnabled(on: $0) }.count
        let all = !devices.isEmpty && allowed == devices.count
        let title = all ? L("Auto-run") : allowed == 0 ? L("Manual") : L("By device")
        return Button { showingApproval = true } label: {
            Label(title, systemImage: all ? "bolt" : "hand.raised")
                .foregroundStyle(all ? Color.sun : .secondary)
        }
        .buttonStyle(PromptControl(active: showingApproval))
        .help(L("Auto-run requires approval on every selected device."))
        .popover(isPresented: $showingApproval, arrowEdge: .top) {
            VStack(alignment: .leading, spacing: 10) {
                Text(L("Auto-run") + " · " + workspace.planner.title).font(.headline)
                Text(L("Auto-run requires approval on every selected device."))
                    .font(.callout).foregroundStyle(.secondary).lineLimit(nil)
                    .fixedSize(horizontal: false, vertical: true)
                ScrollView {
                    VStack(spacing: 10) {
                        ForEach(devices) { machine in
                            Toggle(isOn: Binding(get: { workspace.automaticEnabled(on: machine) },
                                                 set: { workspace.setAutomatic($0, on: machine) })) {
                                Label(machine.name, systemImage: workspace.desktop.icon(for: machine).symbol)
                                    .lineLimit(1).truncationMode(.middle).frame(maxWidth: .infinity, alignment: .leading)
                            }
                            .disabled(!workspace.canAutomate(on: machine))
                            .toggleStyle(.switch).controlSize(.small)
                        }
                    }
                }.frame(height: min(188, CGFloat(devices.count) * 31))
                Text(L("%@ can run commands as your account after 3 seconds. You can pause the countdown.", workspace.planner.title))
                    .font(.caption).foregroundStyle(.secondary).lineLimit(nil).fixedSize(horizontal: false, vertical: true)
            }
            .padding(14).frame(width: 246)
        }
    }

    private var approvalMenu: some View {
        let canChange = workspace.canAutomate && workspace.promptTarget?.id == workspace.selected?.id
        let auto = canChange && workspace.automatic
        let title = auto ? L("Auto-run") : L("Manual")
        return Button { showingApproval = true } label: {
            HStack(spacing: 5) {
                Image(systemName: auto ? "bolt" : "hand.raised")
                    .font(.system(size: 11.5, weight: .medium))
                Text(title).fontWeight(.medium)
            }
            .foregroundStyle(auto ? Color.sun : .secondary)
        }
        .buttonStyle(PromptControl(active: showingApproval))
        .accessibilityLabel(title)
        .help(auto ? L("Run proposals on %@ after 3 seconds, including shell commands.", workspace.selected?.name ?? "") : title)
        .popover(isPresented: $showingApproval, arrowEdge: .top) {
            VStack(alignment: .leading, spacing: 0) {
                if !canChange {
                    Text(workspace.mentionedDevice != nil && workspace.promptTarget?.id != workspace.selected?.id
                         ? L("Switching devices or changing trust requires a new review.")
                         : L("Select a trusted device to enable automatic approval."))
                        .font(.callout).foregroundStyle(.secondary)
                        .lineLimit(nil).fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, 14).padding(.top, 12)
                }
                ChoiceList(choices: [
                    Choice(L("Manual"), "hand.raised", selected: !auto) {
                        if canChange { workspace.automatic = false }
                        showingApproval = false
                    },
                    Choice(L("Auto-run"), "bolt", detail: "3 s", selected: auto, enabled: canChange) {
                        workspace.automatic = true
                        showingApproval = false
                    },
                    Choice(L("Settings"), "slider.horizontal.3", separated: true) {
                        showingApproval = false
                        showSettings(.execution)
                    }
                ], width: 205)
            }
            .frame(width: 205)
        }
    }

    private var modelMenu: some View {
        let prefs = workspace.desktop.configurations[workspace.planner]
        return Button {
            picker = .mode
            showingMode = true
        } label: {
            HStack(spacing: 5) {
                if mode == .prompt {
                    Text(workspace.planner.title)
                    if let model = prefs?.model {
                        Text(model).foregroundStyle(.secondary).truncationMode(.middle).frame(maxWidth: 112)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                } else { Label(mode.title, systemImage: mode.icon) }
                Image(systemName: "chevron.down")
                    .font(.system(size: 9, weight: .semibold)).foregroundStyle(.secondary)
            }
            .foregroundStyle(.primary)
        }
        .buttonStyle(PromptControl(active: showingMode))
        .help(modelHelp)
        .popover(isPresented: $showingMode, arrowEdge: .top) {
            ChoiceList(choices: modelOptions, width: picker == .model ? 280 : 242,
                       back: picker == .mode ? nil : { picker = .mode })
                .id(picker)
        }
    }

    private var modelHelp: String {
        guard mode == .prompt, let prefs = workspace.desktop.configurations[workspace.planner] else {
            return L("Model and input mode")
        }
        return [workspace.planner.client, prefs.model, AgentPreferences.effortLabel(prefs.effort)]
            .compactMap { $0 }.joined(separator: " · ")
    }

    private var modelOptions: [Choice] {
        let desktop = workspace.desktop
        let selectedAgent = workspace.planner
        var options = [Choice]()
        if picker != .mode, let prefs = desktop.configurations[workspace.planner] {
            options.append(Choice(L("Back"), "chevron.left") { picker = .mode })
            if picker == .model {
                options += prefs.models.map { name in
                    Choice(name == "default" ? L("CLI default") : name, "cpu", selected: (prefs.model ?? "default") == name) {
                        showingMode = false
                        Task { await desktop.change(for: selectedAgent, model: name) }
                    }
                }
            } else {
                options += (["default"] + prefs.levels).map { level in
                    Choice(AgentPreferences.effortLabel(level), "dial.medium", selected: prefs.effort == level) {
                        showingMode = false
                        Task { await desktop.change(for: selectedAgent, effort: level) }
                    }
                }
            }
            return options
        }
        for agent in Planner.allCases {
            let pinnedElsewhere = pinned && agent != workspace.planner
            options.append(Choice(agent.title, "terminal", detail: pinnedElsewhere ? L("New session") : nil,
                                  selected: mode == .prompt && workspace.planner == agent,
                                  enabled: !pinnedElsewhere && !desktop.saving && workspace.draft == nil) {
                showingMode = false
                if !pinned { desktop.planner = agent }
                if !session { workspace.mode = .prompt }
            })
        }
        if !session {
            for input in [InputMode.shell, .program] {
                options.append(Choice(input.title, input.icon, selected: input == workspace.mode) {
                    showingMode = false
                    workspace.mode = input
                })
            }
        }
        if mode == .prompt {
            if let prefs = desktop.configurations[workspace.planner] {
                options.append(Choice(L("Model"), "cpu", detail: prefs.model ?? L("Default"),
                                      enabled: prefs.source != "environment" && !desktop.saving,
                                      separated: true, opensList: true) { picker = .model })
                options.append(Choice(L("Reasoning"), "dial.medium", detail: AgentPreferences.effortLabel(prefs.effort),
                                      enabled: !desktop.saving, opensList: true) { picker = .effort })
            }
            options.append(Choice(L("Settings"), "slider.horizontal.3", separated: true) {
                showingMode = false
                showSettings(.agent)
            })
        }
        return options
    }

    private var sendButton: some View {
        Button { submit() } label: {
            Image(systemName: !matches.isEmpty ? "return" : mode == .shell ? "play.fill" : "arrow.up")
                .font(.system(size: mode == .shell ? 12 : 16, weight: .semibold))
                .foregroundStyle(Color.canvas)
                .frame(width: 30, height: 30)
                .background(Color.primary.opacity(disabled ? 0.25 : 0.94), in: Circle())
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .disabled(disabled)
        .accessibilityLabel(!matches.isEmpty ? L("Open") : mode == .shell ? L("Run directly") : L("Send"))
        .help(!matches.isEmpty ? L("Open") : mode == .shell ? L("Run directly") : workspace.willAutoRun ? L("Send and automatically run") : L("Send"))
    }

    private var disabled: Bool {
        if !matches.isEmpty { return false }
        return workspace.selected == nil || workspace.draft != nil || workspace.desktop.saving ||
            (workspace.prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && mode != .program)
    }

    private func chooseDirectory(_ machine: Machine) {
        if machine.local {
            let panel = NSOpenPanel()
            panel.canChooseFiles = false
            panel.canChooseDirectories = true
            panel.prompt = L("Use directory")
            if panel.runModal() == .OK {
                if !session { workspace.selectedID = machine.id }
                workspace.folders[machine.id] = panel.url?.path
            }
        } else {
            remotePath = workspace.folders[machine.id] ?? ""
            editingPath = true
        }
    }

    private func commitPath(_ device: Machine) {
        guard remotePath.hasPrefix("/") else { return }
        if !session { workspace.selectedID = device.id }
        workspace.folders[device.id] = remotePath
        editingPath = false
    }

    private func directoryTag(_ path: String, device: Machine) -> some View {
        HStack(spacing: 5) {
            Image(systemName: "folder")
            Text(URL(fileURLWithPath: path).lastPathComponent).lineLimit(1).truncationMode(.middle)
            if !pinned {
                Button { workspace.folders[device.id] = nil } label: {
                    Image(systemName: "xmark.circle.fill")
                }.buttonStyle(.plain).accessibilityLabel(L("Remove directory"))
            }
        }
        .font(.callout)
        .foregroundStyle(.secondary)
        .padding(.horizontal, 9).padding(.vertical, 4)
        .background(.primary.opacity(0.06), in: Capsule())
        .help(path)
    }

    private func showSettings(_ page: SettingsPage) {
        workspace.pauseAutomatic()
        workspace.desktop.settingsAgent = workspace.planner
        workspace.desktop.settings = page
        openSettings()
    }

    private struct Shortcut: Identifiable {
        let id: String
        let title: String
        let action: () -> Void
        init(_ id: String, _ title: String, _ action: @escaping () -> Void) {
            self.id = id
            self.title = title
            self.action = action
        }
    }

    private var matches: [Shortcut] {
        let input = workspace.prompt.lowercased()
        guard mode == .prompt, input.first == "/", !input.contains(where: \.isWhitespace) else { return [] }
        let desktop = workspace.desktop
        var list = [
            Shortcut("/activity", L("Activity")) { desktop.panel = .activity },
            Shortcut("/fleet", L("Devices")) { workspace.section = .machines },
            Shortcut("/model", L("Model")) { showSettings(.agent) },
            Shortcut("/effort", L("Reasoning effort")) { showSettings(.agent) },
            Shortcut("/usage", L("Usage")) { showSettings(.agent) },
            Shortcut("/diagnostics", L("Diagnostics")) { showSettings(.system) },
            Shortcut("/language", L("Language")) { showSettings(.general) },
            Shortcut("/theme", L("Appearance")) { showSettings(.general) },
            Shortcut("/settings", L("Settings")) { showSettings(.general) },
            Shortcut("/notifications", L("Notifications")) { showSettings(.general) },
            Shortcut("/storage", L("Storage")) { showSettings(.system) },
            Shortcut("/service", L("Local worker")) { showSettings(.system) }
        ]
        if let machine = workspace.selected {
            list.insert(Shortcut("/doctor", L("Check connection")) { desktop.panel = .doctor(machine) }, at: 1)
            list.insert(Shortcut("/files", L("Shared files")) { desktop.panel = .files(machine) }, at: 2)
            if !pinned {
                list.insert(Shortcut("/open", L("Choose working directory…")) { chooseDirectory(machine) }, at: 3)
            }
        }
        if workspace.draft == nil { list.append(Shortcut("/new", L("New session")) { workspace.openSession() }) }
        return list.filter { $0.id.hasPrefix(input) }
    }

    private var shortcuts: some View {
        ScrollViewReader { scroll in
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(Array(matches.enumerated()), id: \.element.id) { index, shortcut in
                        Button { perform(shortcut) } label: {
                            HStack {
                                Text(shortcut.id).font(.body.monospaced()).frame(width: 132, alignment: .leading)
                                Text(shortcut.title).foregroundStyle(.secondary)
                                Spacer()
                                if shortcutIndex == index { Image(systemName: "return").foregroundStyle(.secondary) }
                            }
                            .padding(.horizontal, 10)
                            .frame(height: 32)
                            .background(.primary.opacity(shortcutIndex == index ? 0.06 : 0), in: RoundedRectangle(cornerRadius: 8))
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .id(index)
                    }
                }
            }
            .onChange(of: shortcutIndex) { scroll.scrollTo(shortcutIndex) }
            .frame(height: CGFloat(min(5, matches.count) * 32))
            .padding(6)
            .background(Color.surface, in: RoundedRectangle(cornerRadius: 14))
            .overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(.primary.opacity(0.08)) }
        }
    }

    private func submit() {
        let options = matches
        if options.indices.contains(shortcutIndex) { perform(options[shortcutIndex]) }
        else { workspace.send() }
    }

    private func perform(_ command: Shortcut) {
        workspace.prompt = ""
        command.action()
    }
}

private extension InputMode {
    var icon: String {
        switch self {
        case .prompt: "text.cursor"
        case .shell: "terminal"
        case .program: "checkmark.shield"
        }
    }
}

struct MachineMenu: View {
    let workspace: Workspace
    let machine: Machine
    var showIcon = true
    var allowsRouting = false
    let select: (Machine) -> Void

    @State private var presented = false
    private var automatic: Bool { allowsRouting && workspace.autoSelect }
    private var hint: String { automatic ? L("Choose trusted devices from the prompt") : L("Run on %@", machine.name) }
    private var choices: [Choice] {
        var items = [Choice]()
        if allowsRouting {
            items.append(Choice(L("Auto-select"), "point.3.connected.trianglepath.dotted", selected: automatic) {
                presented = false
                workspace.selectedID = nil
                if let local = workspace.local { workspace.folders[local.id] = nil }
                workspace.focus()
            })
        }
        for item in workspace.machines {
            items.append(Choice(item.name, workspace.desktop.icon(for: item).symbol,
                                selected: !automatic && item.id == machine.id, separated: allowsRouting && item == workspace.machines.first) {
                presented = false
                select(item)
            })
        }
        return items
    }

    var body: some View {
        Button { presented = true } label: {
            HStack(spacing: 5) {
                if showIcon { Image(systemName: automatic ? "point.3.connected.trianglepath.dotted" : workspace.desktop.icon(for: machine).symbol) }
                Text(automatic ? L("Auto-select") : machine.name).lineLimit(1).truncationMode(.middle)
            }
            .foregroundStyle(.secondary)
        }
        .buttonStyle(PromptControl(active: presented))
        .accessibilityLabel(automatic ? L("Auto-select") : L("Run on %@", machine.name))
        .help(hint)
        .popover(isPresented: $presented, arrowEdge: .top) {
            ChoiceList(choices: choices, width: 224)
        }
    }
}
