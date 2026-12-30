import Foundation

struct Nearby: Decodable, Identifiable, Sendable {
    let endpoint: String
    let nearbyPairing: Bool
    var id: String { endpoint }
}

struct Machine: Codable, Identifiable, Hashable, Sendable {
    let device: String
    let alias: String
    let local: Bool

    var id: String { device }
    var name: String { local ? L("This Mac") : alias }
}

struct Fleet: Decodable, Sendable {
    let controller: String
    let devices: [Machine]

    /// Resolve the target before sending anything to a model. An unrecognized
    /// explicit mention must never silently become a local task.
    static func target(in prompt: String, devices: [Machine], selected: Machine) throws -> Machine {
        try mentioned(in: prompt, devices: devices) ?? selected
    }

    static func mentioned(in prompt: String, devices: [Machine]) throws -> Machine? {
        let matches = try mentions(in: prompt, devices: devices)
        guard matches.count <= 1 else { throw BackendError(L("Choose a single device for this task.")) }
        return matches.first
    }

    static func mentions(in prompt: String, devices: [Machine]) throws -> [Machine] {
        let text = prompt.lowercased()
        let words = text.split { !($0.isASCII && ($0.isLetter || $0.isNumber || "-_@".contains($0))) }
        var matches = Set<Machine>()
        for word in words {
            let explicit = word.hasPrefix("@")
            let name = explicit ? word.dropFirst() : word
            // Nicknames can also be ordinary words ("CPU arch", "Visual Studio").
            // Bare names need a destination phrase. @names are always explicit.
            if !explicit {
                let prefix = text[..<word.startIndex].trimmingCharacters(in: .whitespacesAndNewlines)
                let suffix = text[word.endIndex...].trimmingCharacters(in: .whitespacesAndNewlines)
                let preposition = prefix.split(whereSeparator: \.isWhitespace).last
                guard ["在", "到", "用", "让", "讓", "给", "給"].contains(where: prefix.hasSuffix)
                    || ["上", "で", "に", "에서"].contains(where: suffix.hasPrefix)
                    || ["on", "using", "en"].contains(preposition.map(String.init) ?? "") else { continue }
            }
            let options = devices.filter { machine in
                let alias = machine.alias.lowercased().drop(while: { $0 == "@" })
                return name == alias || (machine.local && name == "local")
                    || (explicit && name.count >= 8 && machine.id.hasPrefix(name))
            }
            if explicit && options.isEmpty {
                throw BackendError(L("Unknown device %@. Check its name.", String(word)))
            }
            guard options.count <= 1 else { throw BackendError(L("Unknown device %@. Check its name.", String(word))) }
            matches.formUnion(options)
        }
        if ["这台 mac", "这台mac", "本机", "這台 mac", "這台mac", "本機", "this mac",
            "este mac", "このmac", "この mac", "이 mac"].contains(where: text.contains),
           let local = devices.first(where: \.local) { matches.insert(local) }
        return devices.filter { matches.contains($0) }
    }
}

struct Program: Codable, Hashable, Sendable {
    let mission: String
    let grant: String
    let digest: String
    let outputs: [String]
    let remainingRuns: Int?
    private let args: [ArgumentRule]
    private let expiresMs: Int64
    private let filePolicy: FilePolicy?

    var name: String { mission + "/" + grant }

    var available: Bool {
        args.isEmpty && filePolicy?.imports.isEmpty != false && remainingRuns != 0
            && Double(expiresMs) > Date.now.timeIntervalSince1970 * 1_000
    }

    private struct ArgumentRule: Codable, Hashable {}
    private struct FilePolicy: Codable, Hashable {
        let imports: [ArgumentRule]
    }
}

struct ProgramList: Decodable, Sendable {
    let device: String
    let programs: [Program]
    let capabilities: Capabilities

    var choices: [Program] {
        programs.filter(\.available).sorted { $0.name < $1.name }
    }

    struct Capabilities: Decodable, Sendable {
        let os: String
        let arch: String
        let version: String?
        let personal: String?
        let supportsPersonal: Bool
        let acceleratorHint: String?
        let resources: Resources?
        let parallelism: Int?
        let python: Bool?
        let sandbox: Bool?

        enum CodingKeys: CodingKey { case os, arch, version, personal, acceleratorHint, resources, parallelism, python, sandbox }

        init(from decoder: Decoder) throws {
            let values = try decoder.container(keyedBy: CodingKeys.self)
            os = try values.decode(String.self, forKey: .os)
            arch = try values.decode(String.self, forKey: .arch)
            version = try values.decodeIfPresent(String.self, forKey: .version)
            // Old nodes omit the key. A new restricted node returns null.
            supportsPersonal = values.contains(.personal)
            personal = try values.decodeIfPresent(String.self, forKey: .personal)
            acceleratorHint = try values.decodeIfPresent(String.self, forKey: .acceleratorHint)
            resources = try values.decodeIfPresent(Resources.self, forKey: .resources)
            parallelism = try values.decodeIfPresent(Int.self, forKey: .parallelism)
            python = try values.decodeIfPresent(Bool.self, forKey: .python)
            sandbox = try values.decodeIfPresent(Bool.self, forKey: .sandbox)
        }

        struct Resources: Decodable, Sendable {
            let cpuModel: String?
            let memoryMib: Int?
            let gpuVendor: String?
            let running: Int?
            let queued: Int?
            let osVersion: String?
            let load1m: Double?
            let runtimes: [String]?
            enum CodingKeys: String, CodingKey {
                case cpuModel, memoryMib, gpuVendor, running, queued, osVersion, runtimes
                case load1m
            }
        }
    }
}

struct Receipt: Codable, Sendable {
    let task: String
    let attemptId: String
    let state: String
    let terminal: Bool
    let exitCode: Int?
    let metrics: Metrics
    let artifacts: [Artifact]
    let device: String?
    let mission: String?
    let grant: String?
    let programDigest: String?
    let createdMs: Int64?

    struct Metrics: Codable, Sendable {
        let elapsedMs: Int64?
        var progress: Progress?

        struct Progress: Codable, Sendable {
            let progress: Double?
            let step: String?
        }

        enum CodingKeys: CodingKey { case elapsedMs, progress }

        init(from decoder: Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            elapsedMs = try container.decodeIfPresent(Int64.self, forKey: .elapsedMs)
            // A worker script may publish any JSON. Preserve the receipt even
            // when that script uses a different progress format.
            progress = try? container.decode(Progress.self, forKey: .progress)
        }
    }

    struct Artifact: Codable, Identifiable, Sendable {
        let name: String
        let size: Int
        let digest: String

        var id: String { name }
        var isInline: Bool { size <= 128 * 1024 }
    }

    var label: String {
        Self.label(for: state)
    }

    static func label(for state: String) -> String {
        switch state {
        case "paused": L("Paused")
        case "pending": L("Pending")
        case "checking": L("Checking access…")
        case "sending": L("Submitting…")
        case "reconnecting": L("Reconnecting…")
        case "transferring": L("Transferring…")
        case "needs_review": L("Needs review")
        case "accepted", "starting": L("Starting")
        case "queued": L("Queued")
        case "running": L("Running")
        case "succeeded": L("Completed")
        case "failed": L("Failed")
        case "cancelled": L("Cancelled")
        case "timed_out": L("Timed out")
        case "unknown": L("Unknown")
        case "denied": L("Access expired")
        case "blocked": L("Blocked")
        default: state
        }
    }
}

struct VerifiedResult: Decodable, Sendable {
    let name: String
    let digest: String
    let encoding: String
    let content: String
}

struct Logs: Decodable, Sendable {
    let stdout: String
    let stderr: String
}

struct Execution: Codable, Sendable {
    let script: String
    let directory: String?
    let outputs: [String]
    let epoch: String
}

struct Job: Codable, Identifiable, Sendable {
    let id: String
    let prompt: String
    let machine: Machine
    let program: Program?
    let command: Execution?
    let created: Date?
    let planner: Planner?
    let threadID: UUID?
    var quotedTask: String?
    var receipt: Receipt?

    var mission: String { program?.mission ?? receipt?.mission ?? "personal" }
    var sourceKey: String { [machine.id, mission, id].joined(separator: "/") }
    var arguments: [String: String] {
        ["device": machine.id, "mission": mission, "task": id]
    }

    init(draft: Draft, action: Action) {
        id = "mac-" + UUID().uuidString.lowercased()
        prompt = draft.prompt
        machine = draft.machine
        created = .now
        planner = draft.mode == .prompt ? draft.planner : nil
        threadID = draft.threadID
        quotedTask = draft.quote?.title
        switch action {
        case .program(let selected):
            program = selected
            command = nil
        case .command(let execution):
            program = nil
            command = execution
        }
    }

    /// Flow stages already have a stable worker task. These views are only for
    /// reading results, copying files and opening a device-scoped discussion.
    init(run: FlowRun, index: Int, stage: FlowStatus.Stage) {
        let step = run.plan.steps[index]
        id = stage.task
        prompt = step.title
        machine = run.plan.targets[index]
        program = run.plan.programs?[index]
        command = program == nil ? Execution(script: step.script, directory: nil, outputs: step.outputs, epoch: step.epoch) : nil
        created = run.created
        planner = run.agent
        threadID = nil
        receipt = stage.receipt
    }

    /// A terminal-originated task can be inspected, never resubmitted.
    init(activity: ActivityFeed.Entry, machine: Machine, receipt: Receipt) throws {
        guard activity.kind == "task", activity.device == machine.id, receipt.mission == activity.mission,
              activity.grant == receipt.grant, receipt.task == activity.id else {
            throw BackendError(L("The receipt does not match the request."))
        }
        id = activity.id
        prompt = activity.mission == "personal" ? id : [activity.mission, activity.grant].compactMap { $0 }.joined(separator: "/")
        self.machine = machine
        program = nil
        command = nil
        planner = nil
        created = receipt.createdMs.map { Date(timeIntervalSince1970: Double($0) / 1000) }
        threadID = nil
        self.receipt = receipt
        try validate(receipt)
    }

    func validate(_ receipt: Receipt) throws {
        guard receipt.task == id, receipt.attemptId == "direct-\(id)-1",
              receipt.device == machine.id, receipt.mission == mission,
              self.receipt?.grant == nil || self.receipt?.grant == receipt.grant,
              self.receipt?.programDigest == nil || self.receipt?.programDigest == receipt.programDigest,
              command == nil || (receipt.grant?.hasPrefix("personal-r-") == true && receipt.programDigest != nil),
              program == nil || (receipt.grant == program?.grant && receipt.programDigest == program?.digest)
        else { throw BackendError(L("The receipt does not match the request.")) }
    }
}

enum Action {
    case program(Program)
    case command(Execution)
}

enum Planner: String, Codable, CaseIterable, Sendable {
    case codex, claude

    var title: String { self == .claude ? "Claude" : "Codex" }
    var client: String { self == .claude ? "Claude Code" : "Codex CLI" }

    // Old versions had a single agent. Never apply an existing Codex opt-in
    // to a newly available agent.
    func approvalKey(for device: String) -> String {
        self == .codex ? device : rawValue + ":" + device
    }
}

enum InputMode: String, CaseIterable {
    case prompt
    case shell, program

    var title: String {
        switch self {
        case .prompt: L("Agent")
        case .shell: L("Shell")
        case .program: L("Programs")
        }
    }
}

/// A single-send attachment. Only the source label is kept in the transcript.
struct OutputQuote {
    let device: String
    let agent: Planner
    let title: String
    let text: String

    init(job: Job, agent: Planner, text: String) {
        device = job.machine.id
        self.agent = agent
        title = String(job.displayPrompt.prefix(80))
        self.text = String(text.prefix(2_000))
    }
}

struct Draft: Identifiable {
    let id = UUID()
    let prompt: String
    var machine: Machine
    let directory: String?
    let mode: InputMode
    let threadID: UUID?
    var planner: Planner = .codex
    var quote: OutputQuote?
    var action: Action?
    var route: RoutingScope?
    var flow: FlowPlan?
    var canRun: Bool { action != nil || flow != nil }
    var contextKey: String {
        guard let route else { return machine.id }
        return "auto/" + route.required.sorted().joined(separator: "/")
    }
    var summary = ""
    var choices: [Program] = []
    var error: String?
    var loading = true
    var confirming = false
    // Set only for a fresh task sent from the prompt composer. A session,
    // retry or manual selection always needs the Run button.
    var automaticEpoch: String?
    var countdown: Int?
}

struct Proposal: Decodable, Sendable {
    let agent: Planner
    let kind: String
    let device: String
    let epoch: String?
    let program: String
    let digest: String?
    let summary: String
    let script: String
    let outputs: [String]
    let steps: [FlowStep]?
}

struct Message: Codable, Sendable {
    let role: String
    let text: String
    var taskID: String?
    var quotedTask: String?
}

/// An answer or question in Tasks does not create a job on a worker.
struct TaskReply: Codable, Identifiable, Sendable {
    let id: UUID
    let created: Date
    let machine: Machine
    let agent: Planner
    let prompt: String
    let reply: String
    var quotedTask: String?
}

enum TaskTurn: Identifiable {
    case job(Job)
    case flow(FlowRun)
    case reply(TaskReply)

    var id: String {
        switch self {
        case .job(let job): "task-" + job.id
        case .flow(let flow): flow.id
        case .reply(let reply): "reply-" + reply.id.uuidString
        }
    }

    var date: Date {
        switch self {
        case .job(let job): job.created ?? .distantPast
        case .flow(let flow): flow.created
        case .reply(let reply): reply.created
        }
    }

    func matches(_ term: String) -> Bool {
        if term.isEmpty { return true }
        var fields: [String?]
        switch self {
        case .job(let job):
            fields = [job.prompt, job.machine.name, job.id, job.program?.name, job.receipt?.label, job.command?.script]
        case .flow(let run):
            fields = [run.prompt, run.id, run.plan.summary, run.plan.route, run.status?.state]
            for step in run.plan.steps { fields += [step.title, step.script, step.program?.name] }
            for stage in run.status?.results ?? [] { fields.append(stage.task) }
        case .reply(let reply):
            fields = [reply.prompt, reply.machine.name, reply.reply, reply.agent.title]
        }
        return fields.compactMap { $0 }.contains { $0.localizedCaseInsensitiveContains(term) }
    }
}

struct Conversation: Identifiable, Codable, Sendable {
    let id: UUID
    let machine: Machine
    let directory: String?
    var messages: [Message]
    var planner: Planner?
    var sourceTask: String?
    var agent: Planner { planner ?? .codex }

    var title: String { messages.first?.text ?? L("New session") }
}

struct PlanRequest: Encodable {
    let prompt: String
    let history: [Message]
    let directory: String?
    let discussion: Bool
}
