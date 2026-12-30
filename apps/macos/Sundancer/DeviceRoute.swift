import SwiftUI

/// Keep layout changes local to the action that triggered them. Never
/// animate background refreshes, typing, or the transcript's scroll offset.
enum WorkspaceMotion {
    static let feedback = Animation.easeOut(duration: 0.13)

    static func disclosure(_ reduceMotion: Bool) -> Animation? {
        reduceMotion ? nil : .snappy(duration: 0.25, extraBounce: 0)
    }

    static func reveal(_ reduceMotion: Bool) -> AnyTransition {
        reduceMotion ? .opacity : .opacity.combined(with: .offset(y: -5))
    }
}

/// The opening device travels with the beginning of the conversation. A short
/// transcript leaves it at the top and the latest message near the composer.
struct ConversationScroll<Content: View>: View {
    let opening: DeviceRoute?
    var query = ""
    @ViewBuilder let content: Content

    var body: some View {
        GeometryReader { viewport in
            ScrollView {
                VStack(spacing: 0) {
                    if query.isEmpty {
                        if let opening {
                            opening
                                .frame(maxWidth: .infinity)
                                .padding(.top, 18)
                                .padding(.bottom, 6)
                        }
                        Spacer(minLength: 0)
                    }
                    content
                    Color.clear.frame(height: 1).id("latest")
                }
                .frame(minHeight: viewport.size.height, alignment: .top)
            }
            .defaultScrollAnchor(query.isEmpty ? .bottom : .top)
            // A long transcript's saved offset can be past the end of a single match.
            .id(query)
        }
        .clipped()
    }
}

/// Only show a return path after the worker has returned a terminal receipt.
/// The moving dot indicates direction, never an estimated percentage.
struct DeviceRoute: View {
    enum Phase: Equatable {
        case preparing, review, sending, active, returned, interrupted
        var inMotion: Bool { self == .sending || self == .active }
    }

    let workspace: Workspace
    let target: Machine
    let phase: Phase
    private var plan: FlowPlan?
    private var forward = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    init(workspace: Workspace, draft: Draft) {
        self.workspace = workspace
        target = draft.machine
        plan = draft.flow
        forward = plan != nil
        if draft.error != nil { phase = .interrupted }
        else if draft.confirming { phase = .sending }
        else { phase = draft.loading ? .preparing : .review }
    }

    init(workspace: Workspace, job: Job) {
        self.workspace = workspace
        target = job.machine
        if let receipt = job.receipt {
            phase = receipt.terminal ? (receipt.state == "succeeded" ? .returned : .interrupted) : .active
        } else { phase = .sending }
    }

    init(workspace: Workspace, run: FlowRun) {
        self.workspace = workspace
        target = run.plan.targets[0]
        plan = run.plan
        forward = true
        if run.state == "succeeded" { phase = .returned }
        else if run.status?.terminal == true || run.state == "needs_review" { phase = .interrupted }
        else if run.status?.results.contains(where: { $0.state == "transferring" }) == true { phase = .active }
        else { phase = .preparing }
    }

    private var tint: Color {
        switch phase {
        case .returned: .success
        case .sending, .active, .review: .sun
        default: .secondary
        }
    }

    var body: some View {
        HStack(spacing: 6) {
            if let plan {
                if plan.steps.count == 2 {
                    portrait(plan.targets[0])
                    if plan.steps[1].needs.contains(1) { track }
                    else { Image(systemName: "plus").foregroundStyle(.tertiary) }
                    portrait(plan.targets[1])
                } else {
                    ForEach(plan.participants.prefix(4)) { portrait($0) }
                    if plan.participants.count > 4 { Text("+\(plan.participants.count - 4)").foregroundStyle(.secondary) }
                }
            } else {
                if !target.local && phase != .interrupted, let mac = workspace.local {
                    portrait(mac)
                    track
                }
                portrait(target)
            }
        }
        .help(plan?.route ?? target.name)
        .accessibilityHidden(true)
    }

    private func portrait(_ device: Machine) -> some View {
        HardwarePortrait(icon: workspace.desktop.icon(for: device), online: workspace.catalogs[device.id] != nil)
            .frame(width: 64, height: 48)
    }

    private var track: some View {
        let moving = phase.inMotion && !reduceMotion
        return TimelineView(.animation(minimumInterval: 1 / 24, paused: !moving)) { tick in
            Canvas { context, size in
                let end = size.width, y = size.height * 0.5
                let returned = phase == .returned && !forward
                let directed = phase != .interrupted
                let start = CGPoint(x: 3, y: y)
                let finish = CGPoint(x: end - 3, y: y)
                let dashed = phase == .review || phase == .preparing || phase == .interrupted
                let line = Path { $0.move(to: start); $0.addLine(to: finish) }
                let style = StrokeStyle(lineWidth: 1.25, lineCap: .round, dash: dashed ? [2, 4] : [])
                context.stroke(line, with: .color(tint.opacity(0.48)), style: style)
                if directed {
                    let x = returned ? start.x : finish.x
                    let dx = returned ? 3.5 : -3.5
                    let arrow = Path {
                        $0.move(to: CGPoint(x: x + dx, y: y - 2.8))
                        $0.addLine(to: CGPoint(x: x, y: y))
                        $0.addLine(to: CGPoint(x: x + dx, y: y + 2.8))
                    }
                    context.stroke(arrow, with: .color(tint), style: StrokeStyle(lineWidth: 1.6, lineCap: .round, lineJoin: .round))
                }
                if moving {
                    let progress = tick.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.65) / 1.65
                    let rect = CGRect(x: (end - 12) * progress + 2.5, y: y - 2.5, width: 5, height: 5)
                    context.fill(Path(ellipseIn: rect), with: .color(tint))
                }
            }
        }
        .frame(width: 62, height: 12)
    }
}
