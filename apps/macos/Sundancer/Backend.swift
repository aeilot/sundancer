import Foundation

/// The bundled helper and the terminal share the controller's identity. Model
/// planning and device-owner actions stay outside the public MCP tool catalog.
struct SundancerBackend: Sendable {
    func fleet() async throws -> Fleet {
        try await call("list_devices")
    }

    func catalog(_ machine: Machine) async throws -> ProgramList {
        let result: ProgramList = try await call("list_programs", ["device": machine.id])
        guard result.device == machine.id else { throw BackendError(L("Device identity mismatch.")) }
        return result
    }

    func ready() async throws {
        struct Status: Decodable { let state: String }
        let status: Status = try await cli(["personal", "ready"])
        guard status.state == "running" else { throw BackendError(L("The local worker is stopped.")) }
    }

    func plan(_ draft: Draft, history: [Message]) async throws -> Proposal {
        var recent = history.suffix(10).map { Message(role: $0.role, text: $0.text) }
        // Reserve space in the planner input for the prompt and the live catalog.
        while recent.count > 1, try JSONEncoder().encode(recent).count > 40 * 1024 {
            recent.removeFirst()
        }
        let request = PlanRequest(
            prompt: draft.prompt, history: recent,
            directory: draft.directory, discussion: draft.threadID != nil
        )
        if let route = draft.route {
            struct Request: Encodable {
                let request: PlanRequest
                let candidates: [RoutingScope.Candidate]
            }
            let proposal: Proposal = try await cli(
                ["personal", "route", "--agent", draft.planner.rawValue],
                input: JSONEncoder().encode(Request(request: request, candidates: route.candidates)), timeout: 150
            )
            guard proposal.agent == draft.planner, route.candidates.contains(where: { $0.device == proposal.device }) else {
                throw BackendError(L("The proposal targets a different device."))
            }
            return proposal
        }
        let proposal: Proposal = try await cli(
            ["personal", "plan", "--device", draft.machine.id, "--agent", draft.planner.rawValue],
            input: JSONEncoder().encode(request), timeout: 145
        )
        guard proposal.device == draft.machine.id, proposal.agent == draft.planner else { throw BackendError(L("The proposal targets a different device.")) }
        return proposal
    }

    func submit(_ job: Job) async throws -> Receipt {
        if let command = job.command {
            var args = ["personal", "run", "--device", job.machine.id, "--id", job.id, "--epoch", command.epoch]
            if let directory = command.directory { args += ["--directory", directory] }
            for name in command.outputs { args += ["--output", name] }
            return try await cli(args, input: Data(command.script.utf8))
        }
        guard let program = job.program else { throw BackendError(L("Missing execution plan.")) }
        var args = job.arguments
        args["grant"] = program.grant
        return try await call("start_task", args)
    }

    func status(_ job: Job, cancel: Bool = false) async throws -> Receipt {
        try await call(cancel ? "cancel_task" : "task_status", job.arguments)
    }

    func logs(_ job: Job) async throws -> Logs {
        try await cli(["personal", "logs", "--device", job.machine.id, "--mission", job.mission, job.id])
    }

    func result(_ artifact: Receipt.Artifact, on job: Job) async throws -> VerifiedResult {
        var arguments = job.arguments
        arguments["name"] = artifact.name
        let result: VerifiedResult = try await call("read_result", arguments)
        guard result.name == artifact.name, result.digest == artifact.digest else {
            throw BackendError(L("The result does not match its receipt."))
        }
        return result
    }

    func fetch(_ job: Job, into directory: URL) async throws {
        struct Download: Decodable {
            let files: [Receipt.Artifact]
        }
        let download: Download = try await cli([
            "task", "--device", job.machine.id, "fetch", "--mission", job.mission,
            job.id, "--into", directory.path
        ], timeout: 600)
        guard let expected = job.receipt?.artifacts, download.files.count == expected.count,
              expected.allSatisfy({ item in
                  download.files.contains { $0.name == item.name && $0.digest == item.digest && $0.size == item.size }
              }) else { throw BackendError(L("The result does not match its receipt.")) }
    }

    func controllers() async throws -> [String] {
        struct Trust: Decodable { let controllers: [String] }
        let trust: Trust = try await cli(["personal", "list"])
        return trust.controllers
    }

    func setTrust(for machine: Machine, allow: Bool) async throws {
        struct Decision: Decodable { let trusted: Bool }
        let args = allow ? ["connect", machine.id, "--trust"] : ["revoke", machine.id]
        let decision: Decision = try await cli(["personal"] + args)
        guard decision.trusted == allow else { throw BackendError(L("Could not update trust.")) }
    }

    func discover() async throws -> [Nearby] {
        try await cli(["node", "discover", "--seconds", "3"])
    }

    func call<Value: Decodable & Sendable>(
        _ tool: String, _ arguments: [String: String] = [:]
    ) async throws -> Value {
        let messages: [[String: Any]] = [
            ["jsonrpc": "2.0", "id": 1, "method": "initialize", "params": [
                "protocolVersion": "2025-06-18", "capabilities": [:],
                "clientInfo": ["name": "Sundancer for Mac", "version": "1.0"]
            ]],
            ["jsonrpc": "2.0", "method": "notifications/initialized"],
            ["jsonrpc": "2.0", "id": 2, "method": "tools/call",
             "params": ["name": tool, "arguments": arguments]]
        ]
        var payload = Data()
        for message in messages {
            payload.append(try JSONSerialization.data(withJSONObject: message))
            payload.append(10)
        }
        let mutable = tool == "start_task" || tool == "cancel_task"
        let data = try await run(mutable ? ["mcp"] : ["mcp", "--read-only"], input: payload)
        for line in data.split(separator: 10) {
            let reply = try decoder.decode(Response<Value>.self, from: Data(line))
            guard reply.id == 2 else { continue }
            if let error = reply.error { throw BackendError(error.message) }
            if let value = reply.result?.structuredContent, reply.result?.isError == false {
                return value
            }
            throw BackendError(reply.result?.content?.first?.text ?? L("Sundancer returned no result."))
        }
        throw BackendError(L("Check the local worker and try again."))
    }

    private struct Response<Value: Decodable>: Decodable {
        let id: Int?
        let error: Failure?
        let result: ToolResult?

        struct Failure: Decodable { let message: String }
        struct ToolResult: Decodable {
            let isError: Bool?
            let structuredContent: Value?
            let content: [Content]?
            struct Content: Decodable { let text: String? }
        }
    }

    private var decoder: JSONDecoder {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return decoder
    }

    func cli<Value: Decodable & Sendable>(
        _ args: [String], input: Data = Data(), timeout: TimeInterval = 30
    ) async throws -> Value {
        let data = try await run(args, input: input, timeout: timeout)
        return try decoder.decode(Value.self, from: data)
    }

    static var environment: [String: String] {
        var env = ProcessInfo.processInfo.environment
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        let paths = [env["PATH"] ?? "/usr/bin:/bin", "/opt/homebrew/bin", "/usr/local/bin",
                     home + "/.local/bin", home + "/.cargo/bin"]
        env["PATH"] = paths.joined(separator: ":")
        return env
    }

    static func installed(_ provider: Planner) -> Bool {
        let env = environment
        if let path = env["SUNDANCER_" + provider.rawValue.uppercased() + "_BIN"] {
            return FileManager.default.isExecutableFile(atPath: path)
        }
        return env["PATH", default: ""].split(separator: ":").contains {
            FileManager.default.isExecutableFile(atPath: String($0) + "/" + provider.rawValue)
        }
    }

    static func process(_ args: [String]) throws -> Process {
        let process = Process()
        let env = environment
        let helper = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/sundancer")
        let path = env["SUNDANCER_BIN"] ?? helper.path
        guard FileManager.default.isExecutableFile(atPath: path) else {
            throw BackendError(L("The bundled helper is missing. Reinstall Sundancer."))
        }
        process.environment = env
        process.executableURL = URL(fileURLWithPath: path)
        process.arguments = args
        return process
    }

    // Unlinked files avoid a full pipe when the CLI is waiting for a large
    // prompt or reports diagnostics. No user data appears in argv.
    private static func scratch() throws -> FileHandle {
        guard let file = tmpfile() else { throw BackendError(L("Could not create a temporary file.")) }
        defer { fclose(file) }
        let descriptor = dup(fileno(file))
        guard descriptor >= 0 else { throw BackendError(L("Could not open a temporary file.")) }
        return FileHandle(fileDescriptor: descriptor, closeOnDealloc: true)
    }

    private func run(_ args: [String], input: Data, timeout: TimeInterval = 30) async throws -> Data {
        let process = try Self.process(args)
        return try await withTaskCancellationHandler {
            try Task.checkCancellation()
            return try await withCheckedThrowingContinuation { continuation in
                DispatchQueue.global(qos: .userInitiated).async {
                    do {
                        let stdin = try Self.scratch()
                        let stdout = try Self.scratch()
                        let stderr = try Self.scratch()
                        try stdin.write(contentsOf: input)
                        try stdin.seek(toOffset: 0)
                        process.standardInput = stdin
                        process.standardOutput = stdout
                        process.standardError = stderr
                        try process.run()
                        let deadline = DispatchWorkItem { if process.isRunning { process.terminate() } }
                        DispatchQueue.global().asyncAfter(deadline: .now() + timeout, execute: deadline)
                        defer { deadline.cancel() }
                        process.waitUntilExit()
                        if process.terminationStatus != 0 {
                            try stderr.seek(toOffset: 0)
                            let data = try stderr.read(upToCount: 2048) ?? Data()
                            let message = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
                            throw BackendError(message.isEmpty ? L("Connection timed out. Check the device.") : message)
                        }
                        try stdout.seek(toOffset: 0)
                        continuation.resume(returning: try stdout.readToEnd() ?? Data())
                    } catch {
                        continuation.resume(throwing: error)
                    }
                }
            }
        } onCancel: {
            if process.isRunning { process.terminate() }
        }
    }
}

struct BackendError: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var isRevoked: Bool { message.contains("DENIED") || message.contains("EXPIRED") }

    var errorDescription: String? {
        if isRevoked { return L("Access is missing or has been revoked.") }
        if message.contains("CONFLICT") { return L("The task differs from the original request. Submission stopped.") }
        let planner: Planner = message.lowercased().contains("claude") ? .claude : .codex
        if message.contains("quota exhausted") { return L("%@ quota exhausted.", planner.title) }
        if message.contains("cannot start") || message.contains("login status") {
            return L("Check your %@ installation and sign-in.", planner.client)
        }
        if message.contains("not serving") { return L("The local worker is stopped.") }
        if message.lowercased().contains("device unreachable") {
            return L("Device unreachable. Reconnect and try again.")
        }
        if message.contains("Update this worker first") { return L("Update Sundancer and restart the worker when idle.") }
        if message.contains("no available program") || message.contains("no online trusted devices") {
            return L("Check access in Devices.")
        }
        if message.contains("trust changed") { return L("Device trust changed. Request a new proposal.") }
        if message.contains("requested device was omitted") || message.contains("unavailable target") {
            return L("The proposal targets a different device.")
        }
        if message.contains("program changed or expired") { return L("The grant changed or expired. Choose again.") }
        if message.contains("transfer limit") { return L("The file is too large for this device.") }
        if message.contains("requested file was not produced") { return L("The previous step did not produce the file.") }
        if message.contains("input too large") || message.contains("planning context too large") {
            return L("Shorten the prompt or start a new session.")
        }
        return message
    }
}
