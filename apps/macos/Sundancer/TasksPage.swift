import SwiftUI

struct TasksPage: View {
    let workspace: Workspace

    private var draft: Draft? {
        guard let draft = workspace.draft, draft.threadID == nil else { return nil }
        return draft
    }

    private func opening(for turns: [TaskTurn]) -> DeviceRoute? {
        if let first = turns.first {
            switch first {
            case .job(let job): return DeviceRoute(workspace: workspace, job: job)
            case .flow(let run): return DeviceRoute(workspace: workspace, run: run)
            case .reply: return nil
            }
        }
        return draft.map { DeviceRoute(workspace: workspace, draft: $0) }
    }

    var body: some View {
        let desktop = workspace.desktop
        let term = desktop.search.trimmingCharacters(in: .whitespacesAndNewlines)
        let all = workspace.timeline
        let turns = term.isEmpty ? all : all.filter { $0.matches(term) }
        // Filtering reads cached previews. Typing should not fetch new output per keystroke.
        let recent: Set<String> = term.isEmpty ? Set(all.suffix(3).map(\.id)) : []
        ScrollViewReader { scroll in
            ConversationScroll(opening: opening(for: all), query: term) {
                LazyVStack(alignment: .leading, spacing: 26) {
                    if turns.isEmpty && draft == nil {
                        if !term.isEmpty {
                            ContentUnavailableView(L("No matching tasks"), systemImage: "magnifyingglass")
                        } else if workspace.local != nil {
                            ReadyWorkspace(workspace: workspace)
                        }
                    }
                    ForEach(turns) { turn in
                        switch turn {
                        case .job(let job):
                            JobCard(workspace: workspace, job: job, previewOutput: recent.contains(turn.id))
                        case .flow(let run):
                            FlowCard(workspace: workspace, run: run, previewOutput: recent.contains(turn.id))
                        case .reply(let answer):
                            VStack(alignment: .leading, spacing: 12) {
                                PromptBubble(text: answer.prompt, quotedTask: answer.quotedTask)
                                Text(answer.reply).replyStyle()
                                    .help(answer.agent.title + " · " + answer.machine.name + " · " + taskDate(answer.created))
                            }
                        }
                    }
                    if let draft {
                        DraftCard(workspace: workspace, draft: draft)
                    }
                }
                .pageWidth(vertical: 14)
            }
            .onChange(of: draft?.id) { if draft != nil { scroll.scrollTo("latest", anchor: .bottom) } }
            .onChange(of: draft?.loading) { if draft?.loading == false { scroll.scrollTo("latest", anchor: .bottom) } }
            .onChange(of: all.last?.id) { if term.isEmpty { scroll.scrollTo("latest", anchor: .bottom) } }
            .onChange(of: workspace.focusToken) { scroll.scrollTo("latest", anchor: .bottom) }
        }
    }
}

struct PromptBubble: View {
    let text: String
    var command = false
    var quotedTask: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let quotedTask {
                Label(quotedTask, systemImage: "arrowshape.turn.up.left")
                    .font(.callout).lineLimit(1).truncationMode(.tail).foregroundStyle(.secondary)
            }
            Text(verbatim: text)
                .font(.system(size: command ? 13 : 14, design: command ? .monospaced : .default))
                .lineSpacing(3)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        }
            .padding(.horizontal, 15).padding(.vertical, 10)
            .background(.primary.opacity(0.065), in: RoundedRectangle(cornerRadius: 17, style: .continuous))
            .frame(maxWidth: 540, alignment: .trailing)
            .padding(.leading, 56)
            .frame(maxWidth: .infinity, alignment: .trailing)
    }
}

extension Text {
    func replyStyle() -> some View {
        font(.system(size: 14)).lineSpacing(4)
            .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
    }
}

func taskDate(_ date: Date) -> String {
    let style: Date.FormatStyle = Calendar.current.isDateInToday(date)
        ? .dateTime.hour().minute() : .dateTime.month(.abbreviated).day().hour().minute()
    return date.formatted(style.locale(AppLanguage.selected.locale))
}

private struct ReadyWorkspace: View {
    let workspace: Workspace

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if !workspace.machines.isEmpty {
                ViewThatFits(in: .horizontal) {
                    destinations.fixedSize(horizontal: true, vertical: false)
                    ScrollView(.horizontal) { destinations }
                }
                .frame(maxWidth: .infinity)
                .padding(.bottom, 12)
            }
            if !SundancerBackend.installed(workspace.planner) && workspace.mode == .prompt {
                Text(L("Check your %@ installation and sign-in.", workspace.planner.client)).foregroundStyle(.secondary)
            }
            if workspace.jobs.isEmpty {
                Text(L("Quick tasks")).foregroundStyle(.secondary).fontWeight(.medium).padding(.vertical, 10)
                Divider()
                suggestion(L("System info"), prompt: L("Show the system version and processor"), shell: "uname -msr")
                Divider()
                suggestion(L("Disk space"), prompt: L("Check available disk space"), shell: "df -h /")
            }
        }
        .padding(.vertical, 30)
    }

    private var destinations: some View {
        let named = workspace.mentionedDevices
        let target = workspace.autoSelect ? nil : workspace.promptTarget
        return HStack(spacing: 16) {
            ForEach(workspace.machines) { machine in
                let selected = target?.id == machine.id || named.contains(machine)
                let available = workspace.catalogs[machine.id] != nil
                let unreachable = workspace.unavailable.contains(machine.id)
                Button {
                    if named.isEmpty { workspace.selectedID = workspace.canRoute && selected ? nil : machine.id }
                    workspace.focus()
                } label: {
                    VStack(spacing: 5) {
                        HardwarePortrait(icon: workspace.desktop.icon(for: machine), online: available)
                            .frame(width: 100, height: 74)
                            .overlay(alignment: .bottomTrailing) {
                                if selected {
                                    Image(systemName: "checkmark.circle.fill")
                                        .symbolRenderingMode(.palette).foregroundStyle(Color.canvas, Color.selection)
                                        .font(.system(size: 16, weight: .medium))
                                        .background(Color.canvas, in: Circle()).padding(.bottom, 3)
                                }
                            }
                        Text(machine.name)
                            .font(.system(size: 13, weight: selected ? .semibold : .medium))
                            .lineLimit(1).truncationMode(.middle)
                        Text(available ? L("Online") : unreachable ? L("Unreachable") : L("Connecting…"))
                            .font(.system(size: 11.5)).foregroundStyle(.secondary)
                    }
                    .frame(width: 124).padding(.vertical, 6)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(!named.isEmpty && !selected)
                .accessibilityAddTraits(selected ? .isSelected : [])
                .help(named.isEmpty ? L("Run on %@", machine.name) : L("Device named in your prompt"))
            }
        }
    }

    private func suggestion(_ title: String, prompt: String, shell: String) -> some View {
        Button {
            if workspace.mode == .program { workspace.mode = .prompt }
            workspace.prompt = workspace.mode == .shell ? shell : prompt
            workspace.focus()
        } label: {
            HStack {
                Text(title)
                Spacer()
                if workspace.mode == .shell { Text(shell).font(.body.monospaced()).foregroundStyle(.secondary) }
                Image(systemName: "arrow.down.left").foregroundStyle(.tertiary)
            }
            .frame(height: 42).contentShape(Rectangle())
        }.buttonStyle(.plain)
    }
}

struct DraftCard: View {
    let workspace: Workspace
    let draft: Draft
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if !draft.prompt.isEmpty {
                PromptBubble(text: draft.prompt, command: draft.mode == .shell, quotedTask: draft.quote?.title)
            }
            HStack(spacing: 6) {
                if let plan = draft.flow {
                    FlowRouteLabel(plan: plan)
                } else if draft.route != nil && (draft.loading || draft.error != nil) {
                    Image(systemName: "point.3.connected.trianglepath.dotted").foregroundStyle(.secondary)
                } else if draft.threadID != nil || draft.mode == .shell || draft.quote != nil || draft.route?.required.isEmpty == false {
                    Text(draft.machine.name).fontWeight(.medium)
                } else {
                    MachineMenu(workspace: workspace, machine: draft.machine, showIcon: false) { selected in
                        if selected.id != draft.machine.id { workspace.retryDraft(on: selected) }
                    }
                    .disabled(draft.confirming)
                }
                if draft.loading || draft.confirming {
                    ProgressView().controlSize(.small)
                    Text(draft.confirming ? L("Checking access…") : loadingText).foregroundStyle(.secondary)
                } else if let seconds = draft.countdown {
                    Label(L("Running in %@s", String(seconds)), systemImage: "timer")
                        .foregroundStyle(Color.sun).monospacedDigit()
                        .contentTransition(reduceMotion ? .identity : .numericText(countsDown: true))
                        .animation(reduceMotion ? nil : WorkspaceMotion.feedback, value: seconds)
                } else if draft.canRun {
                    Text(L("Awaiting approval")).foregroundStyle(Color.sun)
                }
                Spacer()
                IconButton(L("Discard proposal"), icon: "xmark") { workspace.closeDraft() }
                    .disabled(draft.confirming)
            }
            .font(.system(size: 13))
            if !draft.loading && !draft.confirming {
                content.transition(WorkspaceMotion.reveal(reduceMotion))
            }
        }
        .animation(WorkspaceMotion.disclosure(reduceMotion), value: draft.loading)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var loadingText: String {
        draft.mode == .prompt ? L("%@ is preparing the task…", draft.planner.title) : L("Connecting…")
    }

    @ViewBuilder private var content: some View {
        if let error = draft.error {
            Text(error).foregroundStyle(.secondary).textSelection(.enabled)
        } else if !draft.summary.isEmpty {
            Text(draft.summary).foregroundStyle(.secondary).textSelection(.enabled)
        }
        if let plan = draft.flow {
            FlowSteps(workspace: workspace, plan: plan)
            if plan.sendsFilesToRemote {
                Label(L("Remote inputs are stored in the receiving device’s command. Don’t send secrets."), systemImage: "lock")
                    .font(.callout).foregroundStyle(.secondary)
            }
        }
        switch draft.action {
        case .program(let program):
            Label(program.name, systemImage: "checkmark.shield").font(.body.monospaced())
            outputs(program.outputs)
        case .command(let command):
            if let path = command.directory {
                Label(path, systemImage: "folder").foregroundStyle(.secondary).textSelection(.enabled)
            }
            Text(command.script).codeBlock()
            outputs(command.outputs)
        case nil:
            if draft.mode == .program && draft.choices.isEmpty && draft.error == nil {
                Text(L("No programs available without arguments.")).foregroundStyle(.secondary)
            }
        }
        HStack {
            if !draft.choices.isEmpty {
                Menu(L("Choose program")) {
                    ForEach(draft.choices, id: \.name) { program in
                        Button(program.name) { workspace.choose(program) }
                    }
                }
                .menuStyle(.borderlessButton).fixedSize()
            }
            Spacer()
            if draft.countdown != nil {
                Button(L("Pause")) { workspace.pauseAutomatic() }
            } else if !draft.prompt.isEmpty {
                Button(L("Edit")) { workspace.closeDraft(edit: true) }
            }
            if draft.canRun {
                Button(draft.countdown != nil ? L("Run now") : L("Run")) { Task { await workspace.confirm() } }
                    .buttonStyle(.borderedProminent)
            } else if draft.error != nil && draft.mode != .shell {
                Button(L("Retry")) { workspace.retryDraft(on: draft.machine) }
            }
        }
    }

    @ViewBuilder private func outputs(_ names: [String]) -> some View {
        if !names.isEmpty {
            Label(names.joined(separator: ", "), systemImage: "doc").foregroundStyle(.secondary)
        }
    }
}

struct JobCard: View {
    let workspace: Workspace
    let job: Job
    var previewOutput = false
    var fromActivity = false
    var inSession = false
    var flow: FlowRun?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var showingLogs = false
    @State private var showingOptions = false
    @State private var reading = false
    @State private var result: VerifiedResult?
    @State private var detailError: String?
    @State private var saving = false
    @State private var previewed = false

    private var success: Bool { job.receipt?.state == "succeeded" }

    private var state: String {
        if let receipt = job.receipt { return receipt.label }
        return workspace.submitting.contains(job.id) ? L("Submitting…") : L("Awaiting receipt")
    }

    private var machineName: String {
        workspace.machines.first(where: { $0.id == job.machine.id })?.name ?? job.machine.name
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !fromActivity && !inSession && flow == nil {
                PromptBubble(text: job.displayPrompt, command: job.command != nil && job.planner == nil && job.command?.script == job.prompt,
                             quotedTask: job.quotedTask)
            }
            header
            if let receipt = job.receipt {
                if !receipt.terminal { progress(receipt) }
                else if !receipt.artifacts.isEmpty { artifacts(receipt) }
                if let code = receipt.exitCode, code != 0, !showingLogs {
                    Text(L("Exit code %@", String(code))).foregroundStyle(.red)
                }
            }
            if !fromActivity, let error = workspace.jobErrors[job.id] {
                Text(error).font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
            }
            if let detailError { Text(detailError).font(.callout).foregroundStyle(.secondary).textSelection(.enabled) }
            if showingLogs {
                if let flow {
                    FlowSteps(workspace: workspace, plan: flow.plan, run: flow, lastPreview: result)
                        .transition(WorkspaceMotion.reveal(reduceMotion))
                } else {
                    LogPanel(workspace: workspace, job: job, preview: result, showingPrompt: !fromActivity)
                        .transition(WorkspaceMotion.reveal(reduceMotion))
                }
            }
        }
        .task(id: job.receipt?.terminal) {
            guard !previewed, !reading, result == nil, let stdout = job.shortOutput else { return }
            previewed = true
            if let cached = workspace.previews?.cached(for: job) {
                result = cached
                return
            }
            guard previewOutput else { return }
            reading = true
            defer { reading = false }
            do {
                let output = try await workspace.result(stdout, on: job)
                if !Task.isCancelled && output.encoding == "utf-8" {
                    withAnimation(reduceMotion ? nil : WorkspaceMotion.feedback) { result = output }
                }
            } catch {
                if !Task.isCancelled { detailError = error.localizedDescription }
            }
        }
    }

    @ViewBuilder private func progress(_ receipt: Receipt) -> some View {
        if let fraction = receipt.metrics.progress?.progress, (0...1).contains(fraction) {
            ProgressView(value: fraction) {
                if let step = receipt.metrics.progress?.step {
                    Text(step).font(.caption).lineLimit(1)
                }
            } currentValueLabel: {
                Text(fraction, format: .percent.precision(.fractionLength(0)))
            }
        } else { ProgressView().progressViewStyle(.linear) }
    }

    private var header: some View {
        HStack(spacing: 6) {
            if job.receipt != nil {
                Button { withAnimation(WorkspaceMotion.disclosure(reduceMotion)) { showingLogs.toggle() } } label: {
                    HStack(spacing: 5) {
                        if let flow { FlowRouteLabel(plan: flow.plan, run: flow) }
                        else { identity }
                        DisclosureChevron(open: showingLogs)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel((flow?.plan.route ?? machineName) + " · " + state + " · " + L("Details"))
                .help([state, job.elapsedText, L("Details")].compactMap { $0 }.joined(separator: " · "))
            } else { identity }
            Spacer()
            if !fromActivity && job.receipt == nil && !workspace.submitting.contains(job.id) {
                Button(L("Check status")) { workspace.reconnect(job) }
                Button(L("Retry original request")) { Task { await workspace.submit(job) } }
            } else if !fromActivity && job.receipt?.terminal == false {
                if workspace.jobErrors[job.id] != nil {
                    Button(L("Reconnect")) { workspace.reconnect(job) }
                }
                Button(L("Stop"), role: .destructive) { Task { await workspace.cancel(job) } }
                    .disabled(workspace.stopping.contains(job.id))
            } else if job.receipt?.terminal == true {
                if let text = discussionOutput { CopyButton(text: text) }
                if saving { ProgressView().controlSize(.small) }
                if !options.isEmpty {
                    IconButton(L("More actions"), icon: "ellipsis") { showingOptions = true }
                        .popover(isPresented: $showingOptions) { ChoiceList(choices: options, width: 298) }
                }
            }
        }
        .font(.system(size: 12))
        .controlSize(.small)
    }

    @ViewBuilder private var identity: some View {
        Text(machineName)
            .font(.system(size: 13, weight: .medium)).lineLimit(1).truncationMode(.middle)
            .foregroundStyle(.secondary)
        if success {
            if job.receipt?.artifacts.isEmpty == true {
                Text(state).foregroundStyle(.secondary)
            }
        } else if let receipt = job.receipt { StatusLabel(state: receipt.state) }
        else { Text(state).foregroundStyle(.secondary) }
    }

    private var options: [Choice] {
        var items = [Choice]()
        if let text = discussionOutput {
            items.append(Choice(L("Quote output"), "arrowshape.turn.up.left", detail: L("2,000 chars max"),
                                enabled: workspace.draft == nil) {
                showingOptions = false
                workspace.quoteOutput(job, text: text, inSession: inSession)
            })
        }
        if job.receipt?.artifacts.isEmpty == false {
            items.append(Choice(L("Download all results"), "arrow.down.to.line", enabled: !saving) {
                showingOptions = false
                Task { @MainActor in
                    await Task.yield()
                    fetch()
                }
            })
        }
        if !inSession {
            items.append(Choice(L("Open in Sessions"), "bubble.left", enabled: workspace.draft == nil) {
                showingOptions = false
                workspace.desktop.panel = nil
                workspace.discuss(job)
            })
        }
        return items
    }

    private var discussionOutput: String? {
        guard let result, result.encoding == "utf-8", !result.content.isEmpty else { return nil }
        return result.content
    }

    @ViewBuilder private func artifacts(_ receipt: Receipt) -> some View {
        ForEach(receipt.artifacts) { item in
            let open = result?.name == item.name
            if !(open && item.name == "stdout.txt" && receipt.artifacts.count == 1) {
                Button {
                    if item.isInline { preview(item) } else { fetch() }
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: item.name == "stdout.txt" ? "terminal" : "doc.text")
                        Text(item.name == "stdout.txt" ? L("Output") : item.name).lineLimit(1).truncationMode(.middle)
                        if item.name != "stdout.txt" {
                            Text(ByteCountFormatter.string(fromByteCount: Int64(item.size), countStyle: .file))
                                .font(.caption).foregroundStyle(.tertiary)
                        }
                        Image(systemName: item.isInline ? (open ? "chevron.up" : "chevron.down") : "arrow.down.to.line")
                            .font(.system(size: 9))
                    }
                    .padding(.horizontal, 10).padding(.vertical, 6)
                    .background(.primary.opacity(0.04), in: RoundedRectangle(cornerRadius: 7))
                    .foregroundStyle(.secondary)
                }
                .buttonStyle(.plain)
                .disabled(reading || saving)
            }
            if let result, open {
                if result.name == "stdout.txt", result.encoding == "utf-8", result.content.utf8.count <= 8192 {
                    let text = result.content.trimmingCharacters(in: .newlines)
                    ScrollView {
                        Text(verbatim: text.isEmpty ? L("No text output") : text)
                            .font(.system(size: 13, design: .monospaced)).lineSpacing(3)
                            .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(maxHeight: 178).fixedSize(horizontal: false, vertical: true)
                    .transition(WorkspaceMotion.reveal(reduceMotion))
                } else {
                    FilePreview(encoding: result.encoding, content: result.content)
                }
            }
        }
        if reading { ProgressView().controlSize(.small).accessibilityLabel(L("Output")) }
    }

    private func preview(_ artifact: Receipt.Artifact) {
        detailError = nil
        if result?.name == artifact.name { result = nil; return }
        reading = true
        Task {
            defer { reading = false }
            do { result = try await workspace.result(artifact, on: job) }
            catch { detailError = error.localizedDescription }
        }
    }

    private func fetch() {
        saveTaskResults(workspace: workspace, job: job, saving: $saving, error: $detailError)
    }
}

@MainActor
func saveTaskResults(workspace: Workspace, job: Job, saving: Binding<Bool>, error: Binding<String?>) {
    let panel = NSOpenPanel()
    panel.canChooseFiles = false
    panel.canChooseDirectories = true
    panel.canCreateDirectories = true
    panel.prompt = L("Save results")
    guard panel.runModal() == .OK, let parent = panel.url else { return }
    guard job.id.range(of: #"^[A-Za-z0-9_-]{1,55}$"#, options: .regularExpression) != nil else {
        error.wrappedValue = L("Invalid task ID.")
        return
    }
    let directory = parent.appendingPathComponent(job.id, isDirectory: true)
    saving.wrappedValue = true
    error.wrappedValue = nil
    Task {
        defer { saving.wrappedValue = false }
        do {
            try await workspace.backend.fetch(job, into: directory)
            NSWorkspace.shared.activateFileViewerSelecting([directory])
        } catch let failure { error.wrappedValue = failure.localizedDescription }
    }
}

struct StatusLabel: View {
    let state: String

    private var style: (String, Color) {
        switch state {
        case "succeeded", "completed": ("checkmark.circle.fill", .success)
        case "failed", "timed_out", "denied": ("exclamationmark.circle", .red)
        case "cancelled", "paused": ("minus.circle", .secondary)
        default: ("circle.dotted", .sun)
        }
    }

    var body: some View {
        HStack(spacing: 4) {
            Image(systemName: style.0).accessibilityHidden(true)
            Text(Receipt.label(for: state))
        }
        .font(.system(size: 12, weight: .medium))
        .foregroundStyle(style.1)
    }
}

struct FilePreview: View {
    let encoding: String
    let content: String

    var body: some View {
        if encoding == "utf-8" {
            let text = content.hasSuffix("\n") ? String(content.dropLast()) : content
            ScrollView {
                Text(verbatim: text.isEmpty ? L("No text output") : text).codeBlock()
            }
            .frame(maxHeight: 210)
            .fixedSize(horizontal: false, vertical: true)
        } else if encoding == "base64", let data = Data(base64Encoded: content), let image = NSImage(data: data) {
            Image(nsImage: image).resizable().scaledToFit().frame(maxHeight: 210)
        } else {
            Text(L("Verified binary file. Save it to open in Finder.")).foregroundStyle(.secondary)
        }
    }
}

struct LogPanel: View {
    let workspace: Workspace
    let job: Job
    let preview: VerifiedResult?
    let showingPrompt: Bool
    var canDownload = false
    @State private var saving = false
    @State private var saveError: String?
    @State private var logs: Logs?
    @State private var logError: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Text(job.program != nil ? L("Program") : job.command != nil ? L("Command") : L("Task"))
                    .fontWeight(.medium)
                if let script = job.command?.script {
                    CopyButton(text: script, title: L("Copy command"))
                }
                Spacer()
                if let date = job.created {
                    Text(taskDate(date)).monospacedDigit().foregroundStyle(.secondary)
                }
                if let duration = job.elapsedText {
                    Text("·").foregroundStyle(.tertiary)
                    Text(duration).monospacedDigit().foregroundStyle(.secondary)
                }
                if let code = job.receipt?.exitCode {
                    Text(L("Exit code %@", String(code))).monospacedDigit()
                        .foregroundStyle(code == 0 ? Color.secondary : .red)
                }
                if canDownload, job.receipt?.artifacts.isEmpty == false {
                    IconButton(L("Download all results"), icon: "arrow.down.to.line") {
                        saveTaskResults(workspace: workspace, job: job, saving: $saving, error: $saveError)
                    }.disabled(saving)
                }
                Divider().frame(height: 11)
                CopyButton(text: job.id, title: L("Copy task ID"), showTitle: true)
            }
            if let directory = job.command?.directory {
                Label(directory, systemImage: "folder").textSelection(.enabled).foregroundStyle(.secondary)
            }
            if let text = job.executionDetail(showingPrompt: showingPrompt) { detailText(text) }
            if let logs {
                if let text = logs.additionalOutput(beside: preview) {
                    Text(L("Log")).foregroundStyle(.secondary).padding(.top, 5)
                    detailText(text)
                }
                if !logs.stderr.isEmpty {
                    Text(L("Standard error")).foregroundStyle(Color.sun).padding(.top, 5)
                    detailText(logs.stderr.trimmingCharacters(in: .newlines))
                }
                if logs.stderr.isEmpty && logs.stdout.isEmpty && job.receipt?.terminal != true {
                    Text(L("No logs yet")).foregroundStyle(.secondary)
                }
            } else if logError == nil {
                ProgressView().controlSize(.small).accessibilityLabel(L("Log"))
            }
            if let logError { Text(logError).foregroundStyle(.secondary) }
            if let saveError { Text(saveError).foregroundStyle(.secondary) }
        }
        .font(.system(size: 12))
        .padding(.leading, 14)
        .overlay(alignment: .leading) { Rectangle().fill(.quaternary).frame(width: 2) }
        .task(id: job.receipt?.terminal) {
            if !job.machine.local, let catalog = workspace.catalogs[job.machine.id],
               catalog.capabilities.personal == nil {
                logError = L("Restricted devices only share status and approved results.")
                return
            }
            repeat {
                do {
                    let updated = try await workspace.backend.logs(job)
                    try Task.checkCancellation()
                    logs = updated
                    logError = nil
                } catch {
                    if !Task.isCancelled { logError = error.localizedDescription }
                }
                if job.receipt?.terminal == true { break }
                try? await Task.sleep(for: .seconds(2))
            } while !Task.isCancelled
        }
    }

    private func detailText(_ text: String) -> some View {
        ScrollView {
            Text(verbatim: text)
                .font(.system(size: 12, design: .monospaced))
                .lineSpacing(2).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(maxHeight: 180).fixedSize(horizontal: false, vertical: true)
    }
}
