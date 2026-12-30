import SwiftUI

@MainActor
@Observable
private final class Pairing {
    private var process: Process?
    private var input: FileHandle?
    private(set) var active = false
    private(set) var request: String?
    private(set) var message: String?
    private(set) var nearby: [Nearby] = []
    private(set) var searching = false

    private struct Event: Decodable {
        let state: String
        let device: String?
    }

    func begin(_ workspace: Workspace) async {
        guard !active else { return }
        active = true
        message = nil
        defer { stop() }
        do {
            let helper = try SundancerBackend.process(["personal", "pair"])
            let output = Pipe()
            let stdin = Pipe()
            let diagnostics = Pipe()
            helper.standardInput = stdin
            helper.standardOutput = output
            helper.standardError = diagnostics
            try helper.run()
            process = helper
            input = stdin.fileHandleForWriting
            for try await line in output.fileHandleForReading.bytes.lines {
                try Task.checkCancellation()
                let event = try JSONDecoder().decode(Event.self, from: Data(line.utf8))
                switch event.state {
                case "waiting":
                    searching = true
                    Task {
                        let devices = try? await workspace.backend.discover()
                        if self.process === helper {
                            nearby = devices ?? []
                            searching = false
                        }
                    }
                case "request":
                    request = event.device
                case "paired":
                    message = L("Device connected")
                    await workspace.refresh()
                    return
                case "declined":
                    message = L("Connection declined")
                    return
                default: break
                }
            }
            if active {
                let data = try diagnostics.fileHandleForReading.readToEnd() ?? Data()
                let detail = String(decoding: data, as: UTF8.self)
                message = detail.isEmpty ? L("The pairing window closed.") : detail
            }
        } catch {
            if !Task.isCancelled && active { message = error.localizedDescription }
        }
    }

    func decide(_ id: String, accept: Bool) {
        guard request == id else { return }
        do {
            try input?.write(contentsOf: Data(((accept ? id : "decline") + "\n").utf8))
            request = nil
        } catch { message = error.localizedDescription }
    }

    func stop() {
        if let process, process.isRunning { process.terminate() }
        try? input?.close()
        input = nil
        process = nil
        active = false
        searching = false
        request = nil
        nearby = []
    }
}

struct DevicesPage: View {
    let workspace: Workspace
    @State private var pairing = Pairing()
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let adding = workspace.desktop.pairing
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                HStack {
                    Spacer()
                    Button {
                        withAnimation(WorkspaceMotion.disclosure(reduceMotion)) {
                            workspace.desktop.pairing.toggle()
                        }
                        if adding { pairing.stop() }
                    } label: {
                        Label(adding ? L("Stop pairing") : L("Connect device"), systemImage: adding ? "xmark" : "plus")
                    }
                    .disabled(workspace.local == nil)
                }
                if adding, let local = workspace.local {
                    pairPanel(local)
                        .transition(WorkspaceMotion.reveal(reduceMotion))
                        .task { await pairing.begin(workspace) }
                        .onDisappear { pairing.stop() }
                }
                if workspace.machines.isEmpty && workspace.loading {
                    ProgressView().frame(maxWidth: .infinity).padding()
                }
                VStack(spacing: 0) {
                    ForEach(workspace.machines) { machine in
                        if machine.id != workspace.machines.first?.id { Divider().padding(.leading, 88) }
                        MachineRow(workspace: workspace, machine: machine, expanded: workspace.desktop.expandedDevice == machine.id) {
                            withAnimation(WorkspaceMotion.disclosure(reduceMotion)) {
                                workspace.desktop.expandedDevice = workspace.desktop.expandedDevice == machine.id ? nil : machine.id
                            }
                        }
                    }
                }
                .clipShape(RoundedRectangle(cornerRadius: 10))
            }
            .pageWidth(vertical: 18)
        }
        .onDisappear { workspace.desktop.pairing = false }
        .task {
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(20))
                if !Task.isCancelled { await workspace.refresh() }
            }
        }
    }

    private func pairPanel(_ local: Machine) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            if let message = pairing.message {
                Text(message).textSelection(.enabled)
            } else if let id = pairing.request {
                Label(L("Compare the full ID on the other device"), systemImage: "link").font(.headline)
                Text(id).codeBlock()
                HStack {
                    Spacer()
                    Button(L("Decline")) { pairing.decide(id, accept: false) }
                    Button(L("Connect")) { pairing.decide(id, accept: true) }.buttonStyle(.borderedProminent)
                }
            } else {
                let command = "sundancer personal connect " + local.id + " --trust"
                HStack {
                    Label(L("Waiting for a device"), systemImage: "antenna.radiowaves.left.and.right").font(.headline)
                    Spacer()
                    if pairing.searching { ProgressView().controlSize(.small) }
                    CopyButton(text: command)
                }
                Text(L("Run this on your device to allow this Mac to run commands as its current user."))
                    .foregroundStyle(.secondary)
                Text(command).codeBlock()
                Text(L("Pairing closes after 5 minutes. Omit --trust to pair without command access."))
                    .font(.callout).foregroundStyle(.secondary)
                ForEach(pairing.nearby.filter { candidate in
                    !workspace.machines.contains { $0.id == candidate.endpoint }
                }) { device in
                    Label(L("Nearby · %@", String(device.endpoint.prefix(12))), systemImage: "desktopcomputer")
                        .foregroundStyle(.secondary).help(device.endpoint)
                }
            }
        }
        .card()
    }
}

private struct MachineRow: View {
    let workspace: Workspace
    let machine: Machine
    let expanded: Bool
    let toggle: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var confirmingTrust = false
    @State private var busy = false
    @State private var hover = false
    @State private var editing = false
    @State private var pickingIcon = false
    @State private var iconHover = false
    @State private var showingIdentity = false
    @State private var name = ""
    @State private var nameError: String?

    private var catalog: ProgramList? { workspace.catalogs[machine.id] }
    private var online: Bool { catalog != nil }
    private var controlsThisMac: Bool { workspace.reviewers.contains(machine.id) }
    private var permitsCommands: Bool { catalog?.capabilities.personal != nil }
    private var canManageTrust: Bool {
        controlsThisMac || workspace.local.flatMap { workspace.catalogs[$0.id] }?.capabilities.supportsPersonal == true
    }
    private var trustCommand: String? {
        workspace.local.map { "sundancer personal connect " + $0.id + " --trust" }
    }

    private var summary: String {
        guard let caps = catalog?.capabilities else {
            return machine.local ? L("Local") : L("Paired")
        }
        let memory = caps.resources?.memoryMib.map { mib in
            (Double(mib) / 1024).formatted(.number.precision(.fractionLength(0...1))) + " GB"
        }
        let cpu = (caps.resources?.cpuModel ?? caps.arch)
            .replacingOccurrences(of: #" (with|w/) Radeon .*"#, with: "", options: .regularExpression)
        let gpu = caps.resources?.gpuVendor.flatMap { $0 == "apple" ? nil : $0.uppercased() }
        let system = caps.os == "macos" ? "macOS" : caps.os.capitalized
        return [system, cpu, memory, gpu].compactMap { $0 }.joined(separator: " · ")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 14) {
                Button { pickingIcon = true } label: {
                    let icon = workspace.desktop.icon(for: machine)
                    ZStack {
                        HardwarePortrait(icon: icon, online: online)
                            .id(icon)
                            .transition(reduceMotion ? .opacity : .scale(scale: 0.92).combined(with: .opacity))
                    }
                        .frame(width: 64, height: 48)
                        .animation(WorkspaceMotion.disclosure(reduceMotion), value: icon)
                        .overlay(alignment: .bottomTrailing) {
                            if iconHover || expanded {
                                Image(systemName: "pencil.circle.fill")
                                    .symbolRenderingMode(.palette)
                                    .foregroundStyle(Color.canvas, Color.selection)
                                    .font(.system(size: 15))
                                    .transition(reduceMotion ? .opacity : .scale(scale: 0.82).combined(with: .opacity))
                            }
                        }
                        .contentShape(Rectangle())
                }
                .onHover { inside in withAnimation(WorkspaceMotion.feedback) { iconHover = inside } }
                .help(L("Change icon"))
                .accessibilityLabel(machine.name + " · " + L("Change icon"))
                .popover(isPresented: $pickingIcon, arrowEdge: .trailing) {
                    DeviceIconPicker(desktop: workspace.desktop, machine: machine)
                }
                Button(action: toggle) {
                    HStack(spacing: 14) {
                        VStack(alignment: .leading, spacing: 4) {
                            HStack(spacing: 5) {
                                Text(machine.name).font(.system(size: 14, weight: .semibold))
                                if permitsCommands && !machine.local && !expanded {
                                    Image(systemName: "checkmark.shield").font(.system(size: 12))
                                        .foregroundStyle(.secondary)
                                        .accessibilityLabel(L("Trusts this Mac"))
                                        .help(L("Trusts this Mac"))
                                }
                            }
                            Text(summary).font(.system(size: 12.5)).foregroundStyle(.secondary).lineLimit(expanded ? nil : 1)
                        }
                        Spacer()
                        HStack(spacing: 6) {
                            Circle().fill(online ? Color.success : .secondary.opacity(0.5)).frame(width: 6, height: 6)
                            Text(online ? L("Online") : workspace.unavailable.contains(machine.id) ? L("Unreachable") : L("Connecting…"))
                                .foregroundStyle(.secondary).font(.system(size: 12)).fixedSize()
                        }
                        Image(systemName: "chevron.right")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundStyle(.tertiary)
                            .rotationEffect(.degrees(expanded ? 90 : 0))
                            .transaction { if reduceMotion { $0.animation = nil } }
                    }
                    .padding(.vertical, 13)
                    .frame(minHeight: 74)
                    .contentShape(Rectangle())
                }
            }
            .padding(.horizontal, 10)
            .background(.primary.opacity(hover && !expanded ? 0.033 : 0), in: RoundedRectangle(cornerRadius: 9))
            .buttonStyle(.plain)
            .onHover { inside in withAnimation(WorkspaceMotion.feedback) { hover = inside } }
            if expanded {
                detail
                    .transition(WorkspaceMotion.reveal(reduceMotion))
            }
        }
        .clipped()
    }

    private var identity: some View {
        HStack(spacing: 3) {
            Button {
                showingIdentity = true
            } label: {
                Text("ID " + machine.id.prefix(8) + "…" + machine.id.suffix(4))
                    .font(.caption.monospaced()).foregroundStyle(.secondary)
            }
            .buttonStyle(.plain)
            .help(L("Show full device ID"))
            .accessibilityLabel(L("Show full device ID"))
            .popover(isPresented: $showingIdentity) {
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text(machine.name).font(.headline)
                        Spacer()
                        CopyButton(text: machine.id, title: L("Copy device ID"))
                    }
                    Text(machine.id).font(.system(size: 12, design: .monospaced))
                        .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                }.padding(14).frame(width: 312)
            }
            CopyButton(text: machine.id, title: L("Copy device ID"))
        }
    }

    private var detail: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack(spacing: 6) {
                if online {
                    if !machine.local {
                        Image(systemName: permitsCommands ? "checkmark.shield" : "lock")
                            .foregroundStyle(.secondary)
                    }
                    Text(machine.local ? L("Local") : permitsCommands ? L("Trusts this Mac") : L("Restricted"))
                        .fontWeight(.medium).lineLimit(2)
                }
                Spacer()
                identity
            }
            if let catalog {
                let caps = catalog.capabilities
                let os = caps.resources?.osVersion.map { caps.os == "macos" ? "macOS " + $0 : $0 }
                let details = [os, caps.arch, caps.version.map { "Sundancer " + $0 }]
                HStack {
                    Text(details.compactMap { $0 }.joined(separator: " · "))
                    if let running = caps.resources?.running, let queued = caps.resources?.queued, running + queued > 0 {
                        Spacer()
                        Text(L("%@ running · %@ queued", String(running), String(queued)))
                            .monospacedDigit().contentTransition(reduceMotion ? .identity : .numericText())
                    }
                }
                .font(.callout).foregroundStyle(.secondary)
                if !catalog.choices.isEmpty {
                    Menu(L("Programs")) {
                        ForEach(catalog.choices, id: \.name) { program in
                            Button(program.name) {
                                workspace.selectedID = machine.id
                                workspace.mode = .program
                                workspace.prompt = program.name
                                workspace.focus()
                            }
                        }
                    }.fixedSize()
                }
                if !machine.local && !permitsCommands, let command = trustCommand {
                    if !caps.supportsPersonal {
                        Text(L("Update Sundancer and restart the worker when idle.")).foregroundStyle(.secondary)
                    }
                    HStack {
                        Text(L("Run once on %@ to trust this Mac.", machine.name))
                        Spacer()
                        CopyButton(text: command)
                    }
                    Text(command).codeBlock()
                }
            }
            if !online, let issue = workspace.connectionErrors[machine.id] {
                Label(issue, systemImage: "exclamationmark.circle")
                    .font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
            }
            HStack(spacing: 12) {
                Button(L("Check connection")) { workspace.desktop.panel = .doctor(machine) }
                Button(L("Shared files")) { workspace.desktop.panel = .files(machine) }.disabled(!online)
                Spacer()
                if !machine.local {
                    Menu {
                        Button(L("Rename…")) {
                            name = String(machine.alias.drop(while: { $0 == "@" }))
                            nameError = nil
                            editing = true
                        }
                        if canManageTrust {
                            Button(controlsThisMac ? L("Revoke control of this Mac…") : L("Allow control of this Mac…")) { confirmingTrust = true }
                                .disabled(busy)
                        }
                    } label: { Image(systemName: "ellipsis.circle").font(.system(size: 16)) }
                    .quietMenu().accessibilityLabel(L("Device actions"))
                    .popover(isPresented: $editing) { renameForm }
                } else if !online {
                    Button(L("Start local worker")) { Task { await workspace.enableLocal() } }
                }
                Button(L("New task")) {
                    workspace.selectedID = machine.id
                    workspace.focus()
                }
                .buttonStyle(.borderedProminent)
                .disabled((!online && !machine.local) || workspace.draft != nil)
            }
            .padding(.top, 6)
            .confirmationDialog(controlsThisMac ? L("Revoke control of this Mac?") : L("Trust %@?", machine.name),
                                isPresented: $confirmingTrust, titleVisibility: .visible) {
                Button(controlsThisMac ? L("Revoke") : L("Allow control"), role: .destructive) {
                    busy = true
                    Task {
                        await workspace.setTrust(machine, allow: !controlsThisMac)
                        busy = false
                    }
                }
                Button(L("Cancel"), role: .cancel) {}
            } message: {
                Text(controlsThisMac ? L("Running processes may continue.") :
                        L("This device can run commands, access files and use the network as your Mac account until revoked. Verify the full ID.") + "\n\n" + machine.id)
            }
        }.padding(.leading, 88).padding(.trailing, 10).padding(.bottom, 18)
    }

    private var renameForm: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(L("Device name")).font(.headline)
            TextField(L("Device name"), text: $name)
            if let nameError { Text(nameError).font(.caption).foregroundStyle(Color.sun) }
            HStack {
                Spacer()
                Button(L("Cancel")) { editing = false }
                Button(L("Save")) {
                    busy = true
                    Task {
                        defer { busy = false }
                        do {
                            try await workspace.backend.rename(machine, to: name)
                            editing = false
                            await workspace.refresh()
                        } catch { nameError = error.localizedDescription }
                    }
                }.keyboardShortcut(.defaultAction)
                .disabled(busy || name.isEmpty || name.count > 22 || machine.alias == "@" + name)
            }
        }.padding().frame(width: 280)
    }
}
