import SwiftUI

struct PanelHeader: View {
    let title: String
    let busy: Bool
    var back: (() -> Void)?
    var refresh: (() -> Void)?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        HStack(spacing: 8) {
            if let back { IconButton(L("Back"), icon: "chevron.left", action: back) }
            Text(title).font(.system(size: 16, weight: .semibold))
            Spacer()
            if busy { ProgressView().controlSize(.small) }
            else if let refresh { IconButton(L("Refresh"), icon: "arrow.clockwise", action: refresh) }
            IconButton(L("Close"), icon: "xmark") { dismiss() }
                .keyboardShortcut(.cancelAction)
        }.padding(.horizontal, 20).padding(.vertical, 14)
    }
}

struct ActivityView: View {
    let workspace: Workspace
    @State private var feed: ActivityFeed?
    @State private var selected: ActivityFeed.Entry?
    @State private var current: Job?
    @State private var busy = false
    @State private var error: String?
    @State private var filter = ""
    @State private var refreshID = UUID()
    @State private var output: VerifiedResult?
    private var entries: [ActivityFeed.Entry] {
        let all = feed?.items ?? []
        guard !filter.isEmpty else { return all }
        return all.filter { item in
            [item.title, item.mission, item.id, device(item)?.name, item.grant, Receipt.label(for: item.state)]
                .compactMap { $0 }.contains { $0.localizedCaseInsensitiveContains(filter) }
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            PanelHeader(title: selected?.title ?? L("Activity"), busy: busy,
                        back: selected == nil ? nil : { select(nil) }, refresh: { refreshID = UUID() })
            if let error {
                Text(error).font(.callout).foregroundStyle(Color.sun).textSelection(.enabled)
                    .padding(.horizontal, 18).padding(.bottom, 6)
            }
            if let selected {
                ScrollView {
                    if let current {
                        JobCard(workspace: workspace, job: current, previewOutput: true, fromActivity: true)
                            .padding(.horizontal, 18).padding(.bottom, 20)
                    } else if selected.kind != "task" { runDetail(selected) }
                }
            } else {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass")
                    TextField(L("Filter by device, mission or ID"), text: $filter)
                        .textFieldStyle(.plain)
                }
                .foregroundStyle(.secondary).padding(9)
                .background(.primary.opacity(0.05), in: RoundedRectangle(cornerRadius: 9))
                .padding(.horizontal, 18)
                if let unavailable = feed?.unavailable, !unavailable.isEmpty {
                    Text(L("Some devices are offline. Results may be incomplete."))
                        .font(.caption).foregroundStyle(.secondary).padding(.top, 8)
                }
                ScrollView {
                    LazyVStack(spacing: 0) {
                        ForEach(entries, id: \.key) { entry in
                            Button { select(entry) } label: { row(entry) }.buttonStyle(.plain)
                            Divider().padding(.leading, 34)
                        }
                    }
                    .padding(.horizontal, 20)
                    .padding(.vertical, 8)
                }
                .overlay {
                    if !busy && entries.isEmpty && error == nil {
                        ContentUnavailableView(L("No matching tasks"), systemImage: "clock")
                    }
                }
            }
        }
        .frame(width: 598, height: 458)
        .background(Color.canvas)
        .task(id: refreshID) { await load() }
    }

    private func row(_ item: ActivityFeed.Entry) -> some View {
        HStack(spacing: 12) {
            Image(systemName: item.kind == "pipeline" ? "point.3.connected.trianglepath.dotted" :
                    item.kind == "matrix" ? "square.grid.2x2" : "terminal")
                .font(.system(size: 15)).foregroundStyle(.secondary).frame(width: 22)
            VStack(alignment: .leading, spacing: 4) {
                Text(title(item)).fontWeight(.medium).lineLimit(1).truncationMode(.middle)
                HStack(spacing: 6) {
                    Text(device(item)?.name ?? item.title)
                    Text("·")
                    Text(taskDate(item.updated))
                }.font(.caption).foregroundStyle(.secondary)
            }
            Spacer()
            StatusLabel(state: item.state)
            Image(systemName: "chevron.right").font(.caption).foregroundStyle(.tertiary)
        }
        .padding(.vertical, 12).contentShape(Rectangle())
    }

    private func title(_ item: ActivityFeed.Entry) -> String {
        if let job = matchingJob(item), !job.prompt.isEmpty { return job.prompt }
        if let grant = item.grant, item.mission != "personal" { return item.mission + "/" + grant }
        return item.mission + " · " + item.id
    }

    private func matchingJob(_ item: ActivityFeed.Entry) -> Job? {
        workspace.jobs.first { $0.machine.id == item.device && $0.mission == item.mission && $0.id == item.id }
    }

    private func device(_ item: ActivityFeed.Entry) -> Machine? {
        workspace.machines.first { $0.id == item.device }
    }

    private func runDetail(_ entry: ActivityFeed.Entry) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(title(entry)).font(.headline).textSelection(.enabled)
                Spacer()
                StatusLabel(state: entry.state)
            }
            if let count = entry.completed {
                LabeledContent(L("Completed"), value: entry.stages.map { "\(count) / \($0)" } ?? String(count))
            }
            if let count = entry.artifactCount {
                LabeledContent(L("Results"), value: String(count))
            }
            ForEach(Array((entry.artifacts ?? []).enumerated()), id: \.offset) { _, item in
                Button {
                    Task {
                        do { output = try await workspace.backend.pipelineResult(entry, file: item) }
                        catch { self.error = error.localizedDescription }
                    }
                } label: {
                    Label(item.stage + " / " + item.name, systemImage: "doc.text")
                }.disabled(item.size > 131072)
            }
            if let output { FilePreview(encoding: output.encoding, content: output.content) }
            HStack {
                Text(entry.id).font(.callout.monospaced()).textSelection(.enabled)
                CopyButton(text: entry.id)
            }
        }.card().padding(.horizontal, 18)
    }

    private func select(_ item: ActivityFeed.Entry?) {
        selected = item
        current = nil
        output = nil
        refreshID = UUID()
    }

    private func load() async {
        let token = refreshID
        busy = true
        error = nil
        defer { if token == refreshID { busy = false } }
        do {
            if let item = selected, item.kind == "task" {
                guard let machine = device(item) else { throw BackendError(L("Device identity mismatch.")) }
                let job = try await workspace.backend.activityJob(item, on: machine)
                try Task.checkCancellation()
                if var original = matchingJob(item), let receipt = job.receipt {
                    try original.validate(receipt)
                    original.receipt = receipt
                    current = original
                } else { current = job }
            } else {
                let data = try await workspace.backend.activity()
                try Task.checkCancellation()
                feed = data
                if let selected { self.selected = data.items.first { $0.key == selected.key } }
            }
        } catch { if !Task.isCancelled { self.error = error.localizedDescription } }
    }
}

struct DoctorView: View {
    let workspace: Workspace
    let machine: Machine
    @State private var report: Checkup.Device?
    @State private var error: String?
    @State private var busy = true
    @State private var request = UUID()

    var body: some View {
        VStack(spacing: 0) {
            PanelHeader(title: L("Check connection"), busy: busy, refresh: { request = UUID() })
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Label(machine.name, systemImage: workspace.desktop.icon(for: machine).symbol).font(.headline)
                    Spacer()
                    if let report {
                        Text(report.available ? L("Online") : L("Unreachable"))
                            .foregroundStyle(report.available ? Color.success : .secondary)
                    }
                }
                if let error { Text(error).foregroundStyle(Color.sun).textSelection(.enabled) }
                if let caps = report?.capabilities {
                    Divider()
                    LabeledContent(L("Operating system"), value: [caps.resources?.osVersion ?? caps.os, caps.arch].joined(separator: " · "))
                    if let version = caps.version { LabeledContent("Sundancer", value: version) }
                    if let slots = caps.parallelism { LabeledContent(L("Parallel slots"), value: slots.formatted()) }
                    if let load = caps.resources?.load1m {
                        LabeledContent(L("1-minute load"), value: load.formatted(.number.precision(.fractionLength(2))))
                    }
                    if let list = caps.resources?.runtimes, !list.isEmpty {
                        LabeledContent(L("Runtimes"), value: list.joined(separator: ", "))
                    }
                    if let python = caps.python { LabeledContent("Python", value: python ? L("Installed") : L("Not found")) }
                }
                HStack {
                    Text(machine.id).font(.caption.monospaced()).textSelection(.enabled).foregroundStyle(.secondary)
                    CopyButton(text: machine.id)
                }
            }.card().padding(.horizontal, 20).padding(.bottom, 20)
        }
        .frame(width: 530)
        .background(Color.canvas)
        .task(id: request) {
            busy = true
            report = nil
            error = nil
            defer { busy = false }
            do { report = try await workspace.backend.doctor(machine) }
            catch { if !Task.isCancelled { self.error = error.localizedDescription } }
        }
    }
}
