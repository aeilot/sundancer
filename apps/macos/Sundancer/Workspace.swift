import Foundation
import Observation
import UserNotifications

enum WorkspaceTab: String, CaseIterable, Identifiable {
    case jobs, machines, sessions

    var title: String {
        switch self {
        case .jobs: L("Tasks")
        case .machines: L("Devices")
        case .sessions: L("Sessions")
        }
    }

    var id: Self { self }
}

@MainActor
@Observable
final class Workspace {
    let backend = SundancerBackend()
    let desktop: Desktop
    private var history = History()
    private let historyDirectory: URL?
    private var controller: String?
    private var historyURL: URL?
    private(set) var previews: OutputPreviews?
    private var planning: Task<Void, Never>?
    private var watchers: [String: Task<Void, Never>] = [:]
    @ObservationIgnored private var probes: [String: Task<ProgramList, Error>] = [:]
    // Only carry turns already sent to the same agent in this task context.
    // Output, logs, direct commands and restored history stay local.
    private struct TaskContext {
        let machine: String
        let directory: String?
        let planner: Planner
        var messages: [Message] = []

        func matches(_ draft: Draft) -> Bool {
            machine == draft.contextKey && directory == draft.directory && planner == draft.planner
        }
    }
    @ObservationIgnored private var context: TaskContext?

    var section: WorkspaceTab = .jobs
    private var inputs: [String: String] = [:]
    private var quotes: [String: OutputQuote] = [:]
    private var inputKey: String {
        section == .sessions ? "session-" + (conversationID?.uuidString ?? "new") : mode.rawValue
    }
    var prompt: String {
        get { inputs[inputKey, default: ""] }
        set { inputs[inputKey] = newValue.isEmpty ? nil : newValue }
    }
    var quote: OutputQuote? {
        get { quotes[inputKey] }
        set { quotes[inputKey] = newValue }
    }

    func quoteOutput(_ job: Job, text: String, inSession: Bool) {
        guard draft == nil else { return }
        desktop.panel = nil
        if inSession {
            guard let currentThread, currentThread.machine.id == job.machine.id else { return }
        } else {
            section = .jobs
            mode = .prompt
        }
        quote = OutputQuote(job: job, agent: planner, text: text)
        desktop.showSearch = false
        desktop.search = ""
        focusToken += 1
    }
    var mode: InputMode = .prompt
    var selectedID: String?
    var conversationID: UUID?
    var folders: [String: String] = [:]
    var focusToken = 0
    var error: String?
    var noticeError: String?
    var notices = UserDefaults.standard.object(forKey: "completionNotices") as? Bool
        ?? (UserDefaults.standard.persistentDomain(forName: "top.aeilot.sundancer.prototype")?["completionNotices"] as? Bool ?? false)

    init(historyDirectory: URL? = nil) {
        self.historyDirectory = historyDirectory
        desktop = Desktop(defaults: historyDirectory == nil ? .standard : nil)
    }

    private(set) var machines: [Machine] = []
    private(set) var catalogs: [String: ProgramList] = [:]
    private(set) var unavailable: Set<String> = []
    private(set) var connectionErrors: [String: String] = [:]
    private(set) var reviewers: Set<String> = []
    private(set) var draft: Draft?
    private(set) var submitting: Set<String> = []
    private(set) var stopping: Set<String> = []
    private(set) var jobErrors: [String: String] = [:]
    private(set) var loading = false

    var jobs: [Job] { history.jobs }
    var flows: [FlowRun] { history.flows ?? [] }
    private var previewJobs: [Job] {
        (jobs + flows.flatMap(\.jobs)).sorted { ($0.created ?? .distantPast) > ($1.created ?? .distantPast) }
    }
    var conversations: [Conversation] { history.conversations }
    var timeline: [TaskTurn] {
        let linked = Set(conversations.flatMap { $0.messages.compactMap(\.taskID) })
        let tasks = jobs.reversed().filter { $0.threadID == nil || !linked.contains($0.id) }.map(TaskTurn.job)
        let turns = tasks + (history.replies ?? []).map(TaskTurn.reply) + flows.map(TaskTurn.flow)
        return turns.sorted { $0.date < $1.date }
    }
    var currentThread: Conversation? { conversations.first { $0.id == conversationID } }
    var planner: Planner { section == .sessions ? currentThread?.agent ?? desktop.planner : desktop.planner }
    var local: Machine? { machines.first(where: \.local) }
    var selected: Machine? {
        if section == .sessions, let currentThread { return currentThread.machine }
        if section == .jobs, let quote { return machines.first { $0.id == quote.device } }
        guard let selectedID else { return local }
        return machines.first { $0.id == selectedID }
    }

    private func trustEpoch(_ machine: Machine) -> String? {
        machine.local ? "local" : catalogs[machine.id]?.capabilities.personal
    }

    func automaticEnabled(on machine: Machine, for agent: Planner? = nil) -> Bool {
        guard let epoch = trustEpoch(machine) else { return false }
        return history.automatic?[(agent ?? desktop.planner).approvalKey(for: machine.id)] == epoch
    }

    func canAutomate(on machine: Machine) -> Bool {
        trustEpoch(machine) != nil
    }

    func setAutomatic(_ enabled: Bool, on machine: Machine, for agent: Planner? = nil) {
        guard let epoch = trustEpoch(machine), machines.contains(where: { $0.id == machine.id }) else { return }
        var next = history
        var approvals = next.automatic ?? [:]
        approvals[(agent ?? desktop.planner).approvalKey(for: machine.id)] = enabled ? epoch : nil
        next.automatic = approvals
        do {
            try save(next)
            if !enabled && draft?.planner == (agent ?? desktop.planner),
               draft?.machine.id == machine.id || draft?.route?.automatic.contains(machine.id) == true {
                pauseAutomatic()
            }
        } catch { self.error = error.localizedDescription }
    }

    var canAutomate: Bool {
        guard let selected else { return false }
        return trustEpoch(selected) != nil
    }

    var automatic: Bool {
        get { selected.map { automaticEnabled(on: $0) } ?? false }
        set {
            if let selected { setAutomatic(newValue, on: selected) }
        }
    }

    func pauseAutomatic() {
        draft?.automaticEpoch = nil
        draft?.countdown = nil
    }

    func focus() {
        section = .jobs
        desktop.showSearch = false
        desktop.search = ""
        focusToken += 1
    }

    func startTask() {
        guard draft == nil else { return }
        context = nil
        focus()
        selectedID = nil
        quote = nil
    }

    func openSession() {
        guard draft == nil else { return }
        conversationID = nil
        desktop.showSearch = false
        desktop.search = ""
        section = .sessions
        focusToken += 1
    }

    var canRoute: Bool { section == .jobs && mode == .prompt && quote == nil }
    var autoSelect: Bool { canRoute && selectedID == nil && local.flatMap { folders[$0.id] } == nil }
    var trustedMachines: [Machine] {
        machines.filter { $0.local || (catalogs[$0.id] != nil && trustEpoch($0) != nil) }
    }
    var mentionedDevices: [Machine] {
        guard canRoute else { return [] }
        return (try? Fleet.mentions(in: prompt, devices: machines)) ?? []
    }

    private func routingScope(required ids: Set<String>) -> RoutingScope {
        let allowed = ids.count > 1 ? trustedMachines.filter { ids.contains($0.id) } : trustedMachines
        let candidates = allowed.compactMap { machine -> RoutingScope.Candidate? in
            guard let epoch = trustEpoch(machine) else { return nil }
            return .init(device: machine.id, epoch: epoch, required: ids.contains(machine.id))
        }
        let enabled = allowed.filter { automaticEnabled(on: $0) }
        return RoutingScope(candidates: candidates, automatic: Set(enabled.map(\.id)), required: ids)
    }

    var promptTarget: Machine? {
        guard let selected else { return nil }
        guard section == .jobs && mode == .prompt else { return selected }
        return try? Fleet.target(in: prompt, devices: machines, selected: selected)
    }

    var mentionedDevice: Machine? {
        guard section == .jobs, mode == .prompt else { return nil }
        return try? Fleet.mentioned(in: prompt, devices: machines)
    }

    var willAutoRun: Bool {
        if autoSelect {
            let devices = mentionedDevices.isEmpty ? trustedMachines : mentionedDevices
            return !devices.isEmpty && devices.allSatisfy { automaticEnabled(on: $0) }
        }
        return canRoute && promptTarget?.id == selected?.id && automatic
    }

    func refresh() async {
        guard !loading else { return }
        loading = true
        defer { loading = false }
        do {
            let fleet = try await backend.fleet()
            if controller != fleet.controller {
                try restore(fleet.controller)
            }
            guard fleet.devices.contains(where: { $0.local && $0.id == fleet.controller }) else {
                throw BackendError(L("Device identity mismatch."))
            }
            var seen = Set<String>()
            machines = fleet.devices.filter {
                ($0.local == ($0.id == fleet.controller)) && seen.insert($0.id).inserted
            }.sorted {
                if $0.local != $1.local { return $0.local }
                return $0.name.localizedStandardCompare($1.name) == .orderedAscending
            }
            catalogs = catalogs.filter { id, _ in machines.contains { $0.id == id } }
            if let selectedID, !machines.contains(where: { $0.id == selectedID }) {
                pauseAutomatic()
                self.selectedID = nil
                error = L("The selected device was removed. Switched to this Mac.")
            }
            reviewers = Set(try await backend.controllers())
            await probe(machines)
        } catch {
            if !Task.isCancelled { self.error = error.localizedDescription }
        }
    }

    func enableLocal() async {
        do {
            try await backend.ready()
            if let local { _ = try await catalog(local) }
        } catch { self.error = error.localizedDescription }
    }

    func setTrust(_ machine: Machine, allow: Bool) async {
        do {
            try await backend.setTrust(for: machine, allow: allow)
            reviewers = Set(try await backend.controllers())
        } catch { self.error = error.localizedDescription }
    }

    private func probe(_ targets: [Machine]) async {
        await withTaskGroup(of: Void.self) { group in
            for machine in targets {
                group.addTask { _ = try? await self.catalog(machine) }
            }
        }
    }

    /// Share a live probe between refresh, the device page and the composer.
    /// Sending a prompt during startup must not silently lose the second device.
    private func catalog(_ machine: Machine) async throws -> ProgramList {
        if let pending = probes[machine.id] { return try await pending.value }
        let identity = controller
        let task = Task { () throws -> ProgramList in
            do {
                let view = try await backend.catalog(machine)
                try Task.checkCancellation()
                guard controller == identity, machines.contains(where: { $0.id == machine.id }) else {
                    throw CancellationError()
                }
                catalogs[machine.id] = view
                unavailable.remove(machine.id)
                connectionErrors[machine.id] = nil
                return view
            } catch {
                if controller == identity && !(error is CancellationError) {
                    catalogs[machine.id] = nil
                    unavailable.insert(machine.id)
                    connectionErrors[machine.id] = String(error.localizedDescription.prefix(280))
                }
                throw error
            }
        }
        probes[machine.id] = task
        defer { if identity == controller { probes.removeValue(forKey: machine.id) } }
        return try await task.value
    }

    private func refreshedScope(_ previous: RoutingScope) async throws -> RoutingScope {
        let missing = machines.filter { machine in
            !machine.local && (catalogs[machine.id] == nil || probes[machine.id] != nil)
                && (previous.required.isEmpty || previous.required.contains(machine.id))
        }
        await probe(missing)
        try Task.checkCancellation()
        let current = routingScope(required: previous.required)
        guard !current.candidates.isEmpty, previous.required.isSubset(of: Set(current.candidates.map(\.device))) else {
            throw BackendError(L("Only online, trusted devices can run together."))
        }
        for item in previous.candidates where item.required {
            guard current.permits(item.device, epoch: item.epoch) else {
                throw BackendError(L("Device trust changed. Request a new proposal."))
            }
        }
        // A device that came online while planning can be proposed but cannot
        // inherit an automatic approval the composer did not show at send time.
        let enabled = previous.automatic.intersection(current.automatic).filter { id in
            previous.permits(id, epoch: current.candidates.first { $0.device == id }?.epoch)
        }
        return RoutingScope(candidates: current.candidates, automatic: enabled, required: previous.required)
    }

    func send() {
        guard let selected, draft == nil else { return }
        let text = prompt.trimmingCharacters(in: .whitespacesAndNewlines)
        let session = section == .sessions
        let input: InputMode = session ? .prompt : mode
        guard !text.isEmpty || input == .program else { return }
        var target = selected
        var route: RoutingScope?
        if input == .prompt && !session {
            do {
                let named = try Fleet.mentions(in: text, devices: machines)
                if named.count == 1 { target = named[0] }
                if named.count > 1 {
                    guard quote == nil && folders[selected.id] == nil else {
                        throw BackendError(L("Remove the folder or quote to use multiple devices."))
                    }
                    route = routingScope(required: Set(named.map(\.id)))
                } else if autoSelect && folders[target.id] == nil && trustEpoch(target) != nil {
                    route = routingScope(required: Set(named.map(\.id)))
                }
            } catch { self.error = error.localizedDescription; return }
        }
        let attachment = quote
        if let attachment, attachment.device != target.id || attachment.agent != planner {
            error = L("Remove the quoted output before changing device or agent.")
            return
        }
        let permitAutomatic = willAutoRun && target.id == selected.id
        error = nil
        quote = nil
        prompt = ""
        let folder = session && currentThread != nil ? currentThread?.directory : folders[target.id]
        if session && currentThread == nil {
            newConversation(on: target, directory: folder)
        }
        let thread = session ? conversationID : nil
        var request = Draft(prompt: text, machine: target, directory: folder, mode: input, threadID: thread, planner: planner)
        request.quote = attachment
        request.route = route
        if let route {
            if selectedID == nil && !route.automatic.isEmpty { request.automaticEpoch = "route" }
        } else if permitAutomatic {
            request.automaticEpoch = trustEpoch(target)
        }
        if !session {
            if input != .prompt || context?.matches(request) != true { context = nil }
            desktop.showSearch = false
            desktop.search = ""
        }
        if route == nil && !session { selectedID = target.id }
        if route != nil && selectedID != nil { selectedID = nil }
        propose(request)
    }

    func propose(_ request: Draft) {
        planning?.cancel()
        draft = request
        planning = Task {
            do {
                try await prepare(request)
            } catch {
                guard draft?.id == request.id, !Task.isCancelled else { return }
                draft?.error = error.localizedDescription
                draft?.loading = false
            }
        }
    }

    private func prepare(_ original: Draft) async throws {
        var request = original
        let machine = request.machine
        if machine.local && catalogs[machine.id] == nil {
            try await backend.ready()
        }
        let catalog = try await catalog(machine)
        try Task.checkCancellation()
        guard draft?.id == request.id else { return }
        var choices = catalog.choices
        var epoch = machine.local ? "local" : catalog.capabilities.personal
        draft?.choices = choices
        if request.mode == .shell {
            guard let epoch else { throw BackendError(L("Check access in Devices.")) }
            let command = Execution(script: request.prompt, directory: request.directory, outputs: [], epoch: epoch)
            draft?.action = .command(command)
            draft?.loading = false
            await confirm()
            return
        }

        let exact = choices.filter { $0.name.lowercased() == request.prompt.lowercased() }
        if request.mode == .program || exact.count == 1 && request.threadID == nil && request.quote == nil {
            if let program = exact.count == 1 ? exact.first : nil {
                draft?.action = .program(program)
            }
            draft?.loading = false
            await scheduleAutomatic(request)
            return
        }
        guard epoch != nil || !choices.isEmpty || request.threadID != nil else {
            throw BackendError(L("Check access in Devices."))
        }
        if let scope = request.route {
            request.route = try await refreshedScope(scope)
            guard draft?.id == request.id else { return }
            draft?.route = request.route
        }
        let messages: [Message]
        if let thread = request.threadID {
            messages = conversations.first { $0.id == thread }?.messages ?? []
        } else if let context, context.matches(request) {
            messages = context.messages.map { message in
                if let id = message.taskID, let receipt = jobs.first(where: { $0.id == id })?.receipt {
                    return Message(role: "result", text: outcome(receipt))
                }
                if let id = message.taskID, let run = flows.first(where: { $0.id == id }) {
                    return Message(role: "result", text: run.plan.route + " · " + Receipt.label(for: run.state))
                }
                return message
            }
        } else { messages = [] }
        let attached = request.quote.map { [Message(role: "result", text: $0.text)] } ?? []
        let proposal = try await backend.plan(request, history: messages + attached)
        try Task.checkCancellation()
        guard draft?.id == request.id else { return }
        if let scope = request.route {
            if proposal.kind == "flow" {
                let plan = try FlowPlan(proposal, scope: scope, machines: machines, catalogs: catalogs)
                try validateTrust(plan)
                draft?.choices = []
                draft?.flow = plan
                draft?.machine = plan.targets[0]
            } else if proposal.kind == "command" || proposal.kind == "program" {
                guard scope.permits(proposal.device, epoch: proposal.epoch),
                      scope.required.isSubset(of: [proposal.device]),
                      let chosen = machines.first(where: { $0.id == proposal.device }) else {
                    throw BackendError(L("The proposal targets a different device."))
                }
                if chosen.id != machine.id {
                    choices = try await self.catalog(chosen).choices
                    try Task.checkCancellation()
                    guard draft?.id == request.id else { return }
                }
                epoch = trustEpoch(chosen)
                guard epoch == proposal.epoch else { throw BackendError(L("Device trust changed. Request a new proposal.")) }
                draft?.machine = chosen
                draft?.choices = choices
            }
        }
        switch proposal.kind {
        case "flow" where draft?.flow != nil: break
        case "program":
            guard let match = choices.first(where: { $0.name == proposal.program && $0.digest == proposal.digest })
            else { throw BackendError(L("Available programs changed. Request a new proposal.")) }
            draft?.action = .program(match)
        case "command":
            guard let epoch, proposal.epoch == epoch, !proposal.script.isEmpty else {
                throw BackendError(L("Device trust changed. Request a new proposal."))
            }
            draft?.action = .command(Execution(
                script: proposal.script, directory: request.directory, outputs: proposal.outputs, epoch: epoch
            ))
        case "clarify", "answer":
            break
        default:
            throw BackendError(L("Invalid response from %@.", request.planner.title))
        }
        draft?.summary = proposal.summary
        draft?.loading = false
        if draft?.canRun != true {
            var next = history
            if let thread = request.threadID {
                guard let index = next.conversations.firstIndex(where: { $0.id == thread }) else { return }
                next.conversations[index].messages += [
                    Message(role: "user", text: request.prompt, quotedTask: request.quote?.title),
                    Message(role: "assistant", text: proposal.summary)
                ]
            } else {
                let reply = TaskReply(id: request.id, created: .now, machine: request.machine, agent: request.planner,
                                      prompt: request.prompt, reply: proposal.summary, quotedTask: request.quote?.title)
                next.replies = (next.replies ?? []) + [reply]
            }
            try save(next)
            if request.threadID == nil { remember(request, summary: proposal.summary) }
            draft = nil
            focusToken += 1
        } else if request.threadID == nil {
            await scheduleAutomatic(request)
        }
    }

    private func remember(_ request: Draft, summary: String, jobID: String? = nil) {
        guard request.mode == .prompt, !summary.isEmpty else {
            context = nil
            return
        }
        if context?.matches(request) != true {
            context = TaskContext(machine: request.contextKey, directory: request.directory, planner: request.planner)
        }
        var messages = context?.messages ?? []
        messages.append(Message(role: "user", text: request.prompt))
        messages.append(Message(role: "assistant", text: summary))
        if let jobID {
            messages.append(Message(role: "result", text: L("Awaiting receipt"), taskID: jobID))
        }
        context?.messages = Array(messages.suffix(10))
    }

    private func validateTrust(_ plan: FlowPlan) throws {
        for (index, step) in plan.steps.enumerated() {
            let machine = plan.targets[index]
            guard machines.contains(where: { $0.id == machine.id }), step.epoch == trustEpoch(machine) else {
                throw BackendError(L("Device trust changed. Request a new proposal."))
            }
            if let pin = step.program {
                guard catalogs[machine.id]?.choices.contains(where: { $0.name == pin.name && $0.digest == pin.digest }) == true else {
                    throw BackendError(L("The grant changed or expired. Choose again."))
                }
            }
        }
    }

    private func automationValid(_ request: Draft, _ epoch: String) -> Bool {
        guard draft?.automaticEpoch == epoch, section == .jobs, mode == .prompt,
              planner == request.planner, request.quote == nil else { return false }
        if let route = request.route {
            guard selectedID == nil, request.flow?.sendsFilesToRemote != true else { return false }
            return (request.flow?.participants ?? [request.machine]).allSatisfy { device in
                route.automatic.contains(device.id) && route.permits(device.id, epoch: trustEpoch(device))
                    && automaticEnabled(on: device, for: request.planner) && folders[device.id] == nil
            }
        }
        return automatic && selected?.id == request.machine.id && trustEpoch(request.machine) == epoch
            && folders[request.machine.id] == request.directory
    }

    private func scheduleAutomatic(_ request: Draft) async {
        guard let epoch = request.automaticEpoch, let ready = draft, ready.canRun else { return }
        for seconds in (0...3).reversed() {
            guard !Task.isCancelled, draft?.id == request.id, draft?.confirming == false else { return }
            guard automationValid(ready, epoch) else {
                pauseAutomatic()
                return
            }
            if seconds == 0 {
                await confirm(automaticEpoch: epoch)
                return
            }
            draft?.countdown = seconds
            try? await Task.sleep(for: .seconds(1))
        }
    }

    func choose(_ program: Program) {
        guard draft?.confirming == false else { return }
        pauseAutomatic()
        draft?.action = .program(program)
        draft?.summary = ""
        draft?.error = nil
    }

    func closeDraft(edit: Bool = false) {
        guard let draft, !draft.confirming else { return }
        planning?.cancel()
        if edit {
            if draft.threadID == nil {
                mode = draft.mode
                if draft.mode == .prompt { desktop.planner = draft.planner }
                selectedID = draft.route == nil ? draft.machine.id : nil
            }
            prompt = draft.prompt
            quote = draft.quote
        }
        if let thread = draft.threadID, !edit,
           conversations.contains(where: { $0.id == thread && $0.messages.isEmpty }) {
            history.conversations.removeAll { $0.id == thread }
            conversationID = nil
            persist()
        }
        self.draft = nil
        focusToken += 1
    }

    func retryDraft(on machine: Machine) {
        guard let draft, !draft.confirming else { return }
        if let quote = draft.quote, quote.device != machine.id { return }
        if draft.route != nil && draft.error != nil {
            closeDraft(edit: true)
            send()
            pauseAutomatic()
            return
        }
        selectedID = machine.id
        propose(Draft(prompt: draft.prompt, machine: machine, directory: folders[machine.id],
                      mode: draft.mode, threadID: draft.threadID, planner: draft.planner, quote: draft.quote))
    }

    func confirm(automaticEpoch: String? = nil) async {
        guard let request = draft, request.canRun, !request.confirming, !request.loading else { return }
        draft?.countdown = nil
        draft?.confirming = true
        do {
            for participant in request.flow?.participants ?? [request.machine] {
                _ = try await catalog(participant)
            }
            guard draft?.id == request.id else { return }
            if let automaticEpoch {
                guard automationValid(request, automaticEpoch) else {
                    draft?.confirming = false
                    pauseAutomatic()
                    return
                }
            }
            if let plan = request.flow {
                try validateTrust(plan)
                let run = FlowRun(draft: request, plan: plan)
                var next = history
                next.flows = [run] + flows
                try save(next)
                remember(request, summary: request.summary, jobID: run.id)
                draft = nil
                await control(run, .start)
                return
            }
            guard let action = request.action, let current = catalogs[request.machine.id] else {
                throw BackendError(L("Missing execution plan."))
            }
            switch action {
            case .program(let program):
                guard current.choices.contains(where: { $0.name == program.name && $0.digest == program.digest })
                else { throw BackendError(L("The grant changed or expired. Choose again.")) }
            case .command(let command):
                let epoch = request.machine.local ? "local" : current.capabilities.personal
                guard epoch == command.epoch else { throw BackendError(L("Device trust changed. Request a new proposal.")) }
            }
            guard draft?.id == request.id else { return }
            let job = Job(draft: request, action: action)
            var next = history
            next.jobs.insert(job, at: 0)
            if let thread = request.threadID {
                guard let i = next.conversations.firstIndex(where: { $0.id == thread }) else {
                    throw BackendError(L("The workspace is not ready."))
                }
                next.conversations[i].messages += [
                    Message(role: "user", text: request.prompt, quotedTask: request.quote?.title),
                    Message(role: "result", text: L("Awaiting receipt"), taskID: job.id)
                ]
            }
            try save(next)
            if request.threadID == nil { remember(request, summary: request.summary, jobID: job.id) }
            draft = nil
            await submit(job)
        } catch {
            draft?.confirming = false
            draft?.error = error.localizedDescription
            draft?.action = nil
            draft?.flow = nil
        }
    }

    func control(_ run: FlowRun, _ action: SundancerBackend.FlowAction) async {
        guard let current = flows.first(where: { $0.id == run.id }), current.status?.terminal != true,
              submitting.insert(run.id).inserted else { return }
        jobErrors[run.id] = nil
        defer {
            submitting.remove(run.id)
            watchFlow(run.id)
        }
        do { try accept(try await backend.flow(action, current)) }
        catch { jobErrors[run.id] = error.localizedDescription }
    }

    private func watchFlow(_ id: String) {
        guard watchers[id] == nil, let initial = flows.first(where: { $0.id == id }),
              initial.status?.terminal != true else { return }
        watchers[id] = Task {
            defer { watchers[id] = nil }
            var delay = 1
            while !Task.isCancelled, let current = flows.first(where: { $0.id == id }),
                  current.status?.terminal != true {
                if !submitting.contains(id) {
                    do {
                        let update = try await backend.flow(.status, current)
                        try Task.checkCancellation()
                        if !submitting.contains(id) {
                            try accept(update)
                            if update.terminal || update.state == "needs_review" { return }
                        }
                        delay = 1
                    } catch {
                        if Task.isCancelled { return }
                        if current.status == nil {
                            if jobErrors[id] == nil { jobErrors[id] = error.localizedDescription }
                            return
                        }
                        jobErrors[id] = L("Reconnecting…")
                        delay = min(delay * 2, 15)
                    }
                }
                try? await Task.sleep(for: .seconds(delay))
            }
        }
    }

    private func accept(_ update: FlowStatus) throws {
        guard let index = flows.firstIndex(where: { $0.id == update.id }) else { return }
        let current = flows[index]
        guard current.status?.terminal != true, (current.status?.updatedMs ?? 0) <= update.updatedMs else { return }
        try current.validate(update)
        jobErrors[update.id] = nil
        if current.status?.updatedMs == update.updatedMs, current.state == update.state,
           current.status?.cancelling == update.cancelling { return }
        var next = history
        next.flows?[index].status = update
        try save(next)
        if update.terminal {
            let completed = flows[index]
            previews?.update(previewJobs)
            for i in completed.plan.outputs {
                if let job = completed.job(at: i), let output = job.shortOutput {
                    Task { _ = try? await result(output, on: job) }
                }
            }
            if notices { Task { await notify(update.id, Receipt.label(for: update.state)) } }
        }
    }

    func submit(_ job: Job) async {
        guard jobs.contains(where: { $0.id == job.id && $0.receipt == nil }),
              submitting.insert(job.id).inserted else { return }
        jobErrors[job.id] = nil
        defer {
            submitting.remove(job.id)
            watch(job)
        }
        do { try accept(try await backend.submit(job), for: job) }
        catch { jobErrors[job.id] = error.localizedDescription }
    }

    func cancel(_ job: Job) async {
        guard job.receipt?.terminal == false, stopping.insert(job.id).inserted else { return }
        defer { stopping.remove(job.id) }
        do { try accept(try await backend.status(job, cancel: true), for: job) }
        catch { self.error = error.localizedDescription }
    }

    private func watch(_ job: Job) {
        guard watchers[job.id] == nil, jobs.contains(where: { $0.id == job.id && $0.receipt?.terminal != true })
        else { return }
        watchers[job.id] = Task {
            defer { watchers[job.id] = nil }
            var delay = 1
            while !Task.isCancelled, let current = jobs.first(where: { $0.id == job.id }),
                  current.receipt?.terminal != true {
                if !submitting.contains(job.id) && !stopping.contains(job.id) {
                    do {
                        let receipt = try await backend.status(current)
                        try Task.checkCancellation()
                        try accept(receipt, for: current)
                        if receipt.terminal { return }
                        delay = 1
                    } catch {
                        if Task.isCancelled { return }
                        let message = error.localizedDescription
                        if current.receipt == nil || (error as? BackendError)?.isRevoked == true {
                            if jobErrors[job.id] == nil { jobErrors[job.id] = message }
                            return
                        }
                        jobErrors[job.id] = L("Reconnecting…")
                        delay = min(delay * 2, 30)
                    }
                }
                try? await Task.sleep(for: .seconds(delay))
            }
        }
    }

    func reconnect(_ job: Job) {
        if let watcher = watchers[job.id] {
            watcher.cancel()
            Task {
                await watcher.value
                watch(job)
            }
        } else {
            watch(job)
        }
        jobErrors[job.id] = nil
    }

    private func accept(_ receipt: Receipt, for job: Job) throws {
        try job.validate(receipt)
        guard let index = jobs.firstIndex(where: { $0.id == job.id }), jobs[index].receipt?.terminal != true else { return }
        jobErrors[job.id] = nil
        var next = history
        next.jobs[index].receipt = receipt
        if let thread = job.threadID,
           let i = next.conversations.firstIndex(where: { $0.id == thread }) {
            if let index = next.conversations[i].messages.firstIndex(where: { $0.taskID == job.id }) {
                next.conversations[i].messages[index] = Message(role: "result", text: outcome(receipt), taskID: job.id)
            } else if receipt.terminal {
                next.conversations[i].messages.append(Message(role: "result", text: outcome(receipt)))
            }
        }
        try save(next)
        let completed = next.jobs[index]
        if let previews, completed.command != nil, let output = completed.shortOutput {
            previews.update(previewJobs)
            Task { [backend] in
                _ = try? await previews.read(output, for: completed, using: backend)
            }
        }
        if receipt.terminal && notices {
            Task { await notify(job.id, receipt.label) }
        }
    }

    func result(_ artifact: Receipt.Artifact, on job: Job) async throws -> VerifiedResult {
        if let previews { return try await previews.read(artifact, for: job, using: backend) }
        return try await backend.result(artifact, on: job)
    }

    private func outcome(_ receipt: Receipt) -> String {
        ([receipt.label] + receipt.artifacts.map(\.name)).joined(separator: " · ")
    }

    func newConversation(on machine: Machine, directory: String?, agent: Planner? = nil, messages: [Message] = [],
                         sourceTask: String? = nil) {
        let thread = Conversation(id: UUID(), machine: machine, directory: directory, messages: messages,
                                  planner: agent ?? desktop.planner, sourceTask: sourceTask)
        history.conversations.insert(thread, at: 0)
        conversationID = thread.id
    }

    func discuss(_ job: Job) {
        guard draft == nil else { return }
        let original = jobs.first { $0.sourceKey == job.sourceKey }
        if let id = original?.threadID, conversations.contains(where: { $0.id == id }) {
            conversationID = id
        } else if let linked = conversations.first(where: { $0.sourceTask == job.sourceKey }) {
            conversationID = linked.id
        } else {
            let source = original ?? job
            var messages = [Message(role: "user", text: source.displayPrompt, quotedTask: source.quotedTask)]
            if let receipt = job.receipt {
                messages.append(Message(role: "result", text: outcome(receipt), taskID: original?.id))
            }
            newConversation(on: source.machine, directory: source.command?.directory, agent: source.planner,
                            messages: messages, sourceTask: source.sourceKey)
            persist()
        }
        section = .sessions
        focusToken += 1
    }

    private struct History: Codable {
        var jobs: [Job] = []
        var flows: [FlowRun]?
        var replies: [TaskReply]?
        var conversations: [Conversation] = []
        var automatic: [String: String]?
    }

    private func restore(_ id: String) throws {
        guard id.count == 64, id.allSatisfy(\.isHexDigit) else { throw BackendError(L("Invalid controller identity.")) }
        let dir = try historyDirectory ?? FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
        ).appendingPathComponent("Sundancer", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let url = dir.appendingPathComponent(id + ".json")
        var restored = History()
        if FileManager.default.fileExists(atPath: url.path) {
            restored = try JSONDecoder().decode(History.self, from: Data(contentsOf: url))
            for run in restored.flows ?? [] { try run.validateStored(for: id) }
        } else if historyDirectory == nil, let data = UserDefaults.standard.data(forKey: "backend.jobs." + id) {
            restored.jobs = try JSONDecoder().decode([Job].self, from: data)
        }
        for watcher in watchers.values { watcher.cancel() }
        for task in probes.values { task.cancel() }
        probes.removeAll()
        connectionErrors.removeAll()
        planning?.cancel()
        draft = nil
        context = nil
        controller = id
        historyURL = url
        history = restored
        let base = historyDirectory ?? FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
        previews = base.map {
            OutputPreviews(directory: $0.appendingPathComponent("top.aeilot.sundancer/Previews/" + id, isDirectory: true))
        }
        previews?.update(previewJobs)
        inputs = [:]
        quotes = [:]
        selectedID = nil
        folders = [:]
        catalogs = [:]
        reviewers = []
        unavailable = []
        jobErrors = [:]
        conversationID = nil
        for job in jobs where job.receipt?.terminal != true { watch(job) }
        for run in flows where run.status?.terminal != true { watchFlow(run.id) }
    }

    private func save(_ next: History) throws {
        guard let historyURL else { throw BackendError(L("The workspace is not ready.")) }
        try JSONEncoder().encode(next).write(to: historyURL, options: .atomic)
        history = next
    }

    private func persist() {
        do { try save(history) }
        catch { self.error = error.localizedDescription }
    }

    func toggleNotices() async {
        noticeError = nil
        do {
            if notices { notices = false }
            else {
                notices = try await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])
                if !notices { noticeError = L("Allow notifications for Sundancer in System Settings.") }
            }
            UserDefaults.standard.set(notices, forKey: "completionNotices")
        } catch { noticeError = error.localizedDescription }
    }

    private func notify(_ id: String, _ label: String) async {
        let content = UNMutableNotificationContent()
        content.title = "Sundancer"
        content.body = L("Task · %@", label)
        content.sound = .default
        try? await UNUserNotificationCenter.current().add(UNNotificationRequest(
            identifier: id, content: content, trigger: nil
        ))
    }
}
