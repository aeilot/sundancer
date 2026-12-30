import Foundation

/// Keep the user's routing and automation choices separate. Only an opaque
/// key for each live candidate goes to the model. The CLI resolves it back.
struct RoutingScope: Sendable {
    struct Candidate: Encodable, Sendable {
        let device: String
        let epoch: String
        let required: Bool
    }
    let candidates: [Candidate]
    let automatic: Set<String>

    let required: Set<String>
    func permits(_ device: String, epoch: String?) -> Bool {
        candidates.contains { $0.device == device && $0.epoch == epoch }
    }
}

struct FlowStep: Codable, Sendable, Equatable {
    struct Input: Codable, Sendable, Equatable {
        let from: Int
        let artifact: String
        let alias: String
    }

    struct ProgramPin: Codable, Sendable, Equatable {
        let mission: String
        let grant: String
        let digest: String
        var name: String { mission + "/" + grant }
    }

    let device: String
    let epoch: String
    let title: String
    let script: String
    let program: ProgramPin?
    let outputs: [String]
    let needs: [Int]
    let inputs: [Input]
}

struct FlowPlan: Codable, Sendable {
    let summary: String
    let steps: [FlowStep]
    let targets: [Machine]
    let programs: [Int: Program]?

    init(_ proposal: Proposal, scope: RoutingScope, machines: [Machine], catalogs: [String: ProgramList]) throws {
        let invalid = BackendError(L("The proposal targets a different device."))
        guard let steps = proposal.steps, (2...8).contains(steps.count),
              proposal.device == steps.first?.device, scope.required.isSubset(of: Set(steps.map(\.device))) else {
            throw invalid
        }
        var targets: [Machine] = []
        var programs: [Int: Program] = [:]
        for (i, step) in steps.enumerated() {
            guard let machine = machines.first(where: { $0.id == step.device }),
                  scope.permits(machine.id, epoch: step.epoch),
                  step.needs.allSatisfy({ $0 >= 1 && $0 <= i }),
                  step.inputs.allSatisfy({ step.needs.contains($0.from) }) else { throw invalid }
            if let pin = step.program {
                guard step.script.isEmpty, step.outputs.isEmpty, step.inputs.isEmpty,
                      let match = catalogs[machine.id]?.choices.first(where: { $0.name == pin.name && $0.digest == pin.digest }) else {
                    throw BackendError(L("Available programs changed. Request a new proposal."))
                }
                programs[i] = match
            } else if step.script.isEmpty { throw invalid }
            targets.append(machine)
        }
        self.programs = programs.isEmpty ? nil : programs
        self.steps = steps
        self.targets = targets
        summary = proposal.summary
    }

    var participants: [Machine] {
        var seen = Set<String>()
        return targets.filter { seen.insert($0.id).inserted }
    }

    var sendsFilesToRemote: Bool {
        steps.indices.contains { !targets[$0].local && !steps[$0].inputs.isEmpty }
    }

    var outputs: [Int] {
        let consumed = Set(steps.flatMap(\.needs))
        return steps.indices.filter { !consumed.contains($0 + 1) }
    }

    /// A non-linear graph must not look like a chain. Collapse parallel
    /// branches into one level and show the exact edges on disclosure.
    var levels: [[Int]] {
        var depth: [Int] = []
        for step in steps {
            depth.append((step.needs.compactMap { n in
                depth.indices.contains(n - 1) ? depth[n - 1] : nil
            }.max() ?? -1) + 1)
        }
        return (0...(depth.max() ?? 0)).map { level in
            steps.indices.filter { depth[$0] == level }
        }
    }

    var route: String {
        levels.map { group in
            group.map { targets[$0].name }.joined(separator: " + ")
        }.joined(separator: "  →  ")
    }
}

struct FlowStatus: Codable, Sendable {
    let id: String
    let state: String
    let terminal: Bool
    let cancelling: Bool
    let updatedMs: Int64
    let results: [Stage]

    struct Stage: Codable, Sendable {
        let task: String
        let state: String
        let grant: String?
        let digest: String?
        let receipt: Receipt?
        let error: String?
    }
}

struct FlowRun: Codable, Identifiable, Sendable {
    let id: String
    let created: Date
    let prompt: String
    let agent: Planner
    let plan: FlowPlan
    var status: FlowStatus?

    init(draft: Draft, plan: FlowPlan) {
        id = "flow-" + draft.id.uuidString.lowercased().replacingOccurrences(of: "-", with: "")
        created = .now
        prompt = draft.prompt
        agent = draft.planner
        self.plan = plan
    }

    func job(at index: Int) -> Job? {
        guard let status, status.results.indices.contains(index),
              status.results[index].receipt != nil else { return nil }
        return Job(run: self, index: index, stage: status.results[index])
    }

    var jobs: [Job] { plan.steps.indices.compactMap(job(at:)) }
    var completed: Int { status?.results.filter { $0.state == "succeeded" }.count ?? 0 }
    var state: String { status?.state ?? "pending" }

    var activeSteps: [Int] {
        guard let status, !status.terminal, state != "needs_review" else { return [] }
        return status.results.indices.filter {
            let stage = status.results[$0]
            return stage.receipt?.terminal != true &&
                !["pending", "cancelled", "failed", "blocked", "denied", "needs_review"].contains(stage.state)
        }
    }

    // Decoding a saved run bypasses FlowPlan.init. Check the relationships
    // used for indexing before rendering or starting a watcher.
    func validateStored(for controller: String) throws {
        let invalid = BackendError(L("The receipt does not match the request."))
        guard (2...8).contains(plan.steps.count), plan.targets.count == plan.steps.count else { throw invalid }
        for (index, step) in plan.steps.enumerated() {
            let machine = plan.targets[index]
            guard machine.id == step.device, machine.local == (step.device == controller),
                  step.needs.allSatisfy({ $0 > 0 && $0 <= index }),
                  step.inputs.allSatisfy({ step.needs.contains($0.from) }),
                  plan.programs?[index]?.name == step.program?.name,
                  plan.programs?[index]?.digest == step.program?.digest else { throw invalid }
        }
        if let status { try validate(status) }
    }

    func validate(_ update: FlowStatus) throws {
        let invalid = BackendError(L("The receipt does not match the request."))
        guard update.id == id, update.results.count == plan.steps.count,
              plan.targets.count == plan.steps.count else { throw invalid }
        for (i, stage) in update.results.enumerated() {
            guard stage.task == id + "-" + String(i + 1),
                  plan.steps[i].device == plan.targets[i].id else { throw invalid }
            if let previous = status?.results[i], previous.grant != nil {
                guard previous.grant == stage.grant, previous.digest == stage.digest else { throw invalid }
            }
            if let receipt = stage.receipt {
                guard receipt.grant == stage.grant, receipt.programDigest == stage.digest else { throw invalid }
                try Job(run: self, index: i, stage: stage).validate(receipt)
            }
            if stage.state == "succeeded" || update.state == "succeeded" {
                guard stage.receipt?.state == "succeeded", stage.receipt?.terminal == true else { throw invalid }
            }
        }
    }
}

extension SundancerBackend {
    enum FlowAction: String { case start, status, cancel, resume }

    func flow(_ action: FlowAction, _ run: FlowRun) async throws -> FlowStatus {
        let data = action == .start ? try JSONEncoder().encode(run.plan.steps) : Data()
        let status: FlowStatus = try await cli(["personal", "flow", action.rawValue, run.id], input: data)
        try run.validate(status)
        return status
    }
}
