import SwiftUI

struct DisclosureChevron: View {
    let open: Bool
    var body: some View {
        Image(systemName: "chevron.right")
            .font(.system(size: 9, weight: .semibold)).foregroundStyle(.tertiary)
            .rotationEffect(.degrees(open ? 90 : 0))
            .frame(width: 11, height: 11).accessibilityHidden(true)
    }
}

/// The moving underline follows *observed* work. Parallel steps each get a
/// mark, and never claim that a transfer happened between the devices.
struct FlowRouteLabel: View {
    let plan: FlowPlan
    var run: FlowRun?
    @Namespace private var marker
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let active = run?.activeSteps ?? []
        let levels = plan.levels
        let linear = levels.count == plan.steps.count
        HStack(spacing: 6) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 7) {
                    ForEach(Array(levels.enumerated()), id: \.offset) { level, group in
                        if level != 0 { Image(systemName: "arrow.right").font(.system(size: 10)).foregroundStyle(.tertiary) }
                        ForEach(group, id: \.self) { i in
                            if i != group.first { Text("+").foregroundStyle(.tertiary) }
                            Text(plan.targets[i].name)
                                .foregroundStyle(active.contains(i) ? Color.primary : .secondary)
                                .overlay(alignment: .bottom) {
                                    if active.contains(i) {
                                        // A finished branch must not slide into another
                                        // branch which was already running in parallel.
                                        Capsule().fill(Color.sun).frame(height: 1.5)
                                            .matchedGeometryEffect(id: linear && !reduceMotion ? -1 : i, in: marker)
                                            .offset(y: 3)
                                            .transition(.opacity)
                                    }
                                }
                        }
                    }
                }.fixedSize()
                Text(plan.route).lineLimit(1).truncationMode(.middle).foregroundStyle(.secondary)
            }
            if let run {
                if run.state == "succeeded" {
                    Image(systemName: "checkmark").font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(Color.success).transition(.opacity)
                } else if run.status?.terminal == true || run.state == "needs_review" {
                    StatusLabel(state: run.state)
                } else {
                    Text("\(run.completed)/\(plan.steps.count)")
                        .font(.system(size: 12)).monospacedDigit().foregroundStyle(.secondary)
                        .contentTransition(reduceMotion ? .identity : .numericText())
                }
            }
        }
        .font(.system(size: 13, weight: .medium)).lineLimit(1)
        .animation(WorkspaceMotion.disclosure(reduceMotion), value: active)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(plan.route)
    }
}

struct FlowCard: View {
    let workspace: Workspace
    let run: FlowRun
    let previewOutput: Bool
    @State private var expanded = false
    @State private var texts: [Int: VerifiedResult]?
    @State private var checkedResults = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var working: String {
        if run.status?.cancelling == true { return L("Stopping…") }
        guard let status = run.status else { return L("Submitting…") }
        let active = run.activeSteps
        if active.contains(where: { status.results[$0].state == "transferring" }) { return L("Transferring…") }
        if active.contains(where: { status.results[$0].state == "reconnecting" }) { return L("Reconnecting…") }
        var seen = Set<String>()
        let titles = active.map { run.plan.steps[$0].title }.filter { seen.insert($0).inserted }
        return titles.isEmpty ? Receipt.label(for: run.state) : titles.joined(separator: " · ")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            PromptBubble(text: run.prompt)
            // One final result gets the same controls as any other task.
            if run.state == "succeeded", run.plan.outputs.count == 1,
               let i = run.plan.outputs.first, let last = run.job(at: i) {
                JobCard(workspace: workspace, job: last, previewOutput: previewOutput, flow: run)
            } else {
                header
                if let error = workspace.jobErrors[run.id] {
                    Text(error).font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
                } else if run.status?.terminal != true && run.state != "needs_review" {
                    Text(working).font(.callout).foregroundStyle(.secondary)
                        .lineLimit(2).contentTransition(.opacity)
                        .animation(reduceMotion ? nil : WorkspaceMotion.feedback, value: working)
                } else if !expanded, let error = run.status?.results.first(where: { $0.error != nil })?.error {
                    Text(BackendError(error).localizedDescription).font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
                }
                if let texts {
                    parallelOutput(texts)
                        .transition(WorkspaceMotion.reveal(reduceMotion))
                } else if run.status?.terminal == true && checkedResults && !expanded {
                    ForEach(run.plan.outputs, id: \.self) { i in
                        if let job = run.job(at: i), job.receipt?.state == "succeeded" {
                            JobCard(workspace: workspace, job: job, previewOutput: previewOutput, fromActivity: true)
                        }
                    }
                }
                if expanded {
                    FlowSteps(workspace: workspace, plan: run.plan, run: run, previews: texts)
                        .transition(WorkspaceMotion.reveal(reduceMotion))
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .animation(WorkspaceMotion.disclosure(reduceMotion), value: run.state)
        .animation(reduceMotion ? nil : WorkspaceMotion.feedback, value: checkedResults)
        .task(id: run.state) {
            guard run.status?.terminal == true else { return }
            await collectShortResults()
            // Avoid flashing one toolbar per device while the short previews load.
            if !Task.isCancelled { checkedResults = true }
        }
    }

    private func name(_ i: Int) -> String {
        let device = run.plan.targets[i]
        let repeated = run.plan.outputs.filter { run.plan.targets[$0].id == device.id }.count > 1
        return repeated ? device.name + " · " + run.plan.steps[i].title : device.name
    }

    private func collectShortResults() async {
        guard run.state == "succeeded", run.plan.outputs.count > 1 else { return }
        var collected = [Int: VerifiedResult]()
        for i in run.plan.outputs {
            guard !Task.isCancelled, let job = run.job(at: i), job.receipt?.artifacts.count == 1,
                  let file = job.shortOutput else { return }
            if let cached = workspace.previews?.cached(for: job) { collected[i] = cached }
            else if previewOutput, let result = try? await workspace.result(file, on: job),
                    result.encoding == "utf-8" { collected[i] = result }
            else { return }
        }
        if !Task.isCancelled { texts = collected }
    }

    private func parallelOutput(_ values: [Int: VerifiedResult]) -> some View {
        ScrollView {
            Grid(alignment: .leading, horizontalSpacing: 18, verticalSpacing: 7) {
                ForEach(run.plan.outputs, id: \.self) { i in
                    GridRow(alignment: .firstTextBaseline) {
                        Text(name(i)).font(.callout).foregroundStyle(.secondary)
                            .lineLimit(2).truncationMode(.middle)
                        Text(verbatim: values[i]?.content.trimmingCharacters(in: .newlines) ?? "")
                            .font(.system(size: 13, design: .monospaced)).lineSpacing(3)
                            .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            }
        }.frame(maxHeight: 216).fixedSize(horizontal: false, vertical: true)
    }

    private var header: some View {
        HStack(spacing: 6) {
            Button {
                withAnimation(WorkspaceMotion.disclosure(reduceMotion)) { expanded.toggle() }
            } label: {
                HStack(spacing: 5) {
                    FlowRouteLabel(plan: run.plan, run: run)
                    DisclosureChevron(open: expanded)
                }.contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(run.plan.route + " · " + Receipt.label(for: run.state) + " · " + L("Details"))
            .help(run.plan.route)
            Spacer()
            if let texts {
                let combined = run.plan.outputs.map { name($0) + "\n" + (texts[$0]?.content.trimmingCharacters(in: .newlines) ?? "") }
                CopyButton(text: combined.joined(separator: "\n\n"))
            }
            Group {
                if run.status == nil && workspace.jobErrors[run.id] != nil {
                    Button(L("Check status")) { Task { await workspace.control(run, .status) } }
                    Button(L("Retry original request")) { Task { await workspace.control(run, .start) } }
                } else if let status = run.status, !status.terminal {
                    if status.state == "needs_review" {
                        Button(L("Reconnect")) { Task { await workspace.control(run, .resume) } }
                    }
                    if !status.cancelling {
                        Button(L("Stop"), role: .destructive) { Task { await workspace.control(run, .cancel) } }
                    }
                }
            }
            .disabled(workspace.submitting.contains(run.id))
        }.controlSize(.small)
    }
}

/// Only one disclosure is open at a time. No per-step run or retry buttons.
struct FlowSteps: View {
    let workspace: Workspace
    let plan: FlowPlan
    var run: FlowRun?
    var lastPreview: VerifiedResult?
    var previews: [Int: VerifiedResult]?
    @State private var opened: Int?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            ForEach(plan.steps.indices, id: \.self) { i in
                let step = plan.steps[i]
                let stage = run?.status?.results[i]
                Button {
                    withAnimation(WorkspaceMotion.disclosure(reduceMotion)) { opened = opened == i ? nil : i }
                    if run == nil { workspace.pauseAutomatic() }
                } label: {
                    HStack(spacing: 8) {
                        Text(String(i + 1)).monospacedDigit().foregroundStyle(.tertiary).frame(width: 15)
                        Text(plan.targets[i].name).fontWeight(.medium).lineLimit(1)
                        Text(step.title).foregroundStyle(.secondary).lineLimit(2)
                        Spacer()
                        if let stage { StatusLabel(state: stage.state) }
                        DisclosureChevron(open: opened == i)
                    }
                    .padding(.vertical, 5)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(opened == i ? L("Details") : L("Show command"))
                if !step.inputs.isEmpty {
                    ForEach(step.inputs, id: \.alias) { file in
                        Label("\(file.from) · \(file.artifact) → \(file.alias)", systemImage: "doc")
                            .font(.caption.monospaced()).foregroundStyle(.secondary)
                            .padding(.leading, 24).lineLimit(1).truncationMode(.middle)
                    }
                }
                if let error = stage?.error {
                    Text(BackendError(error).localizedDescription).foregroundStyle(.secondary)
                        .textSelection(.enabled).padding(.leading, 24)
                }
                if opened == i {
                    Group {
                        if let run, let job = run.job(at: i) {
                            LogPanel(workspace: workspace, job: job,
                                     preview: plan.outputs == [i] ? lastPreview : previews?[i],
                                     showingPrompt: false, canDownload: true)
                        } else if let program = step.program {
                            Label(program.name, systemImage: "checkmark.shield").font(.body.monospaced())
                        } else {
                            Text(step.script).codeBlock()
                            if !step.outputs.isEmpty {
                                Label(step.outputs.joined(separator: ", "), systemImage: "doc").foregroundStyle(.secondary)
                            }
                        }
                    }
                    .padding(.leading, 24).padding(.bottom, 6)
                    .transition(WorkspaceMotion.reveal(reduceMotion))
                }
            }
            if let run {
                CopyButton(text: run.id, title: L("Copy group ID"), showTitle: true)
                    .font(.caption).padding(.leading, 24).padding(.top, 6)
            }
        }.font(.system(size: 13))
    }
}
