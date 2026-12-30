import SwiftUI

struct SettingsView: View {
    let workspace: Workspace
    @AppStorage("language") private var language = AppLanguage.system
    @AppStorage("appearance") private var appearance = Appearance.system
    @State private var noticesBusy = false
    @State private var usage: UsageReport?
    @State private var userModel = ""
    @State private var agentError: String?

    var body: some View {
        @Bindable var desktop = workspace.desktop
        TabView(selection: $desktop.settings) {
            general
                .tabItem { Label(L("General"), systemImage: "gearshape") }
                .tag(SettingsPage.general)
            execution
                .tabItem { Label(L("Execution"), systemImage: "play.circle") }
                .tag(SettingsPage.execution)
            agent
                .tabItem { Label(L("Models"), systemImage: "slider.horizontal.3") }
                .tag(SettingsPage.agent)
            SystemSettingsView(workspace: workspace)
                .tabItem { Label(L("System"), systemImage: "cpu") }
                .tag(SettingsPage.system)
        }
        .formStyle(.grouped)
        .frame(width: 540, height: 430)
        .onAppear {
            workspace.pauseAutomatic()
            desktop.settingsAgent = workspace.planner
        }
        .task {
            if workspace.local == nil { await workspace.refresh() }
            await desktop.refresh()
        }
    }

    private var general: some View {
        Form {
            Section {
                Picker(L("Language"), selection: $language) {
                    ForEach(AppLanguage.allCases, id: \.self) { language in
                        Text(language.title).tag(language)
                    }
                }
                Picker(L("Appearance"), selection: $appearance) {
                    ForEach(Appearance.allCases, id: \.self) { style in
                        Text(style.title).tag(style)
                    }
                }
                .pickerStyle(.segmented)
                .frame(minWidth: 270)
            }
            Section {
                Toggle(L("Notify when a task finishes"), isOn: Binding(
                    get: { workspace.notices },
                    set: { _ in
                        noticesBusy = true
                        Task {
                            await workspace.toggleNotices()
                            noticesBusy = false
                        }
                    }
                ))
                .disabled(noticesBusy)
                if let error = workspace.noticeError { Text(error).foregroundStyle(.secondary).font(.callout) }
            } header: { Text(L("Notifications")) }
            Section {
                HStack(spacing: 12) {
                    Image(nsImage: NSApp.applicationIconImage)
                        .resizable().frame(width: 44, height: 44)
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Sundancer").font(.headline)
                        Text(L("Version %@", Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "1.0"))
                            .foregroundStyle(.secondary)
                    }

                }
            }
        }
    }

    private var providerPicker: some View {
        @Bindable var desktop = workspace.desktop
        return Picker(L("Agent"), selection: $desktop.settingsAgent) {
            ForEach(Planner.allCases, id: \.self) { planner in
                Text(planner.client).tag(planner)
            }
        }
        .pickerStyle(.segmented)
        .disabled(desktop.saving)
        .onChange(of: desktop.settingsAgent) { userModel = "" }
    }

    private var execution: some View {
        Form {
            Section {
                providerPicker
                ForEach(workspace.machines) { machine in
                    Toggle(isOn: Binding(
                        get: { workspace.automaticEnabled(on: machine, for: workspace.desktop.settingsAgent) },
                        set: { workspace.setAutomatic($0, on: machine, for: workspace.desktop.settingsAgent) }
                    )) {
                        Label(machine.name, systemImage: workspace.desktop.icon(for: machine).symbol)
                        if !workspace.canAutomate(on: machine) {
                            Text(L("Requires an online, trusted device."))
                        }
                    }
                    .disabled(!workspace.canAutomate(on: machine))
                }
            } header: { Text(L("Auto-run")) }
            footer: {
                Text(L("%@ can run commands as your account after 3 seconds. You can pause the countdown.", workspace.desktop.settingsAgent.title))
            }
            Section {
                Label(L("Session proposals always need your confirmation."), systemImage: "bubble.left")
                Label(L("Switching devices or changing trust requires a new review."), systemImage: "hand.raised")
                Label(L("Shell mode runs your command immediately."), systemImage: "terminal")
            }
            .font(.callout)
        }
    }

    private var agent: some View {
        let desktop = workspace.desktop
        let agent = desktop.settingsAgent
        return Form {
            Section {
                providerPicker
                LabeledContent(agent.client) {
                    Label(SundancerBackend.installed(agent) ? L("Installed") : L("Not found"),
                          systemImage: SundancerBackend.installed(agent) ? "checkmark.circle" : "exclamationmark.triangle")
                }
                if let preferences = desktop.configurations[agent] {
                    Picker(L("Model"), selection: Binding(
                        get: { preferences.model ?? "default" },
                        set: { model in Task { await desktop.change(for: agent, model: model) } }
                    )) {
                        ForEach(preferences.models, id: \.self) { id in
                            Text(id == "default" ? L("CLI default") : id).tag(id)
                        }
                    }
                    .disabled(preferences.source == "environment")
                    if preferences.source == "environment" {
                        Text(L("The environment sets the model.")).foregroundStyle(.secondary)
                    } else {
                        HStack {
                            TextField(L("Custom model ID"), text: $userModel)
                                .onSubmit { saveModel() }
                            Button(L("Save")) { saveModel() }.disabled(!validModel)
                        }
                    }
                    Picker(L("Reasoning effort"), selection: Binding(
                        get: { preferences.effort },
                        set: { level in Task { await desktop.change(for: agent, effort: level) } }
                    )) {
                        ForEach(["default"] + preferences.levels, id: \.self) { level in
                            Text(AgentPreferences.effortLabel(level)).tag(level)
                        }
                    }
                }
                if let error = desktop.error(for: agent) { Text(error).textSelection(.enabled).foregroundStyle(Color.sun) }
            } footer: {
                Text(L("Model settings are shared with the Sundancer terminal."))
            }
            .disabled(desktop.saving)
            Section {
                if let tokens = usage?.byAgent[agent.rawValue] {
                    LabeledContent(L("Input tokens"), value: tokens.input.formatted())
                    LabeledContent(L("Output tokens"), value: tokens.output.formatted())
                    LabeledContent(L("Cached input"), value: tokens.cachedInput.formatted())
                } else if let error = agentError {
                    Text(error).foregroundStyle(.secondary)
                } else {
                    Text(L("No recorded usage")).foregroundStyle(.secondary)
                }
                ForEach(usage?.pools.filter { $0.pool.lowercased().contains(agent.rawValue) } ?? [], id: \.pool) { pool in
                    ForEach(pool.windows, id: \.window) { window in
                        if let used = window.usedPct, window.resetsMs.map({ Double($0) / 1000 > Date.now.timeIntervalSince1970 }) ?? true {
                            LabeledContent(window.window, value: L("%@ used", (used / 100).formatted(.percent.precision(.fractionLength(0)))))
                        }
                    }
                }
            } header: { Text(L("Usage")) }
        }
        .task {
            do { usage = try await workspace.backend.cli(["quota", "show"]) }
            catch { if !Task.isCancelled { agentError = error.localizedDescription } }
        }
    }

    private var validModel: Bool {
        !userModel.isEmpty && userModel.count <= 200 && !userModel.contains(where: \.isWhitespace)
    }

    private func saveModel() {
        guard validModel else { return }
        let agent = workspace.desktop.settingsAgent
        let model = userModel
        Task {
            await workspace.desktop.change(for: agent, model: model)
            if workspace.desktop.settingsAgent == agent && workspace.desktop.error(for: agent) == nil && model == userModel {
                userModel = ""
            }
        }
    }
}

private struct SystemSettingsView: View {
    let workspace: Workspace
    @State private var node: NodeStatus?
    @State private var service: ServiceStatus?
    @State private var report: Diagnostics?
    @State private var busy = false
    @State private var failure: String?
    @State private var restarting = false

    var body: some View {
        Form {
            Section {
                if let node {
                    LabeledContent(L("Local worker")) {
                        HStack(spacing: 5) {
                            Circle().fill(node.state == "running" ? Color.success : Color.secondary).frame(width: 7, height: 7)
                            Text(node.state == "running" ? L("Running") : L("Stopped"))
                            if let version = node.version { Text(version) }
                        }
                    }
                    if node.job != nil {
                        Button(L("Restart idle worker…")) { restarting = true }
                            .disabled(busy)
                    } else if node.state == "stopped" {
                        Button(L("Start local worker")) {
                            Task {
                                await workspace.enableLocal()
                                await load()
                            }
                        }.disabled(busy)
                    }
                }
                if let service {
                    LabeledContent(L("Login service"), value: service.running ? L("Running") :
                        service.definition == "absent" ? L("Not installed") : L("Stopped"))
                }
                if let report {
                    LabeledContent(L("Backend version"), value: report.version)
                    LabeledContent(L("Active jobs"), value: report.jobs.active.formatted())
                }
                if let failure { Text(failure).foregroundStyle(Color.sun).textSelection(.enabled) }
            } header: {
                HStack {
                    Text(L("Diagnostics"))
                    Spacer()
                    if busy { ProgressView().controlSize(.small) }
                    else { IconButton(L("Refresh"), icon: "arrow.clockwise") { Task { await load() } } }
                }
            }
            if let storage = report?.storage {
                Section {
                    LabeledContent(L("Space on disk"), value: bytes(storage.allocatedBytes))
                    LabeledContent(L("Results"), value: bytes(storage.resultsBytes))
                    LabeledContent(L("Snapshots"), value: bytes(storage.snapshotsBytes))
                    if storage.partial { Text(L("Some paths could not be measured.")).foregroundStyle(.secondary) }
                } header: { Text(L("Storage")) }
            }
        }
        .task { await load() }
        .confirmationDialog(L("Restart the local worker?"), isPresented: $restarting, titleVisibility: .visible) {
            Button(L("Restart")) { Task { await load(restart: true) } }
            Button(L("Cancel"), role: .cancel) {}
        } message: {
            Text(L("Only an idle, managed worker can restart."))
        }
    }

    private func bytes(_ count: Int64) -> String {
        ByteCountFormatter.string(fromByteCount: count, countStyle: .file)
    }

    private func load(restart: Bool = false) async {
        guard !busy else { return }
        busy = true
        defer { busy = false }
        failure = nil
        do {
            let backend = workspace.backend
            if restart {
                let status: NodeStatus = try await backend.cli(["node", "status"])
                guard status.endpoint == workspace.local?.id, let id = status.job, id == node?.job else {
                    throw BackendError(L("The worker changed. Refresh and try again."))
                }
                node = try await backend.cli(["node", "restart"])
                await workspace.refresh()
            } else {
                node = try await backend.cli(["node", "status"])
            }
            service = try await backend.cli(["service", "status"])
            report = try await backend.cli(["diagnostics"])
        } catch { if !Task.isCancelled { failure = error.localizedDescription } }
    }
}
