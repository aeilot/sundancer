import Foundation
import Observation

enum DesktopPanel: Identifiable, Equatable {
    case activity
    case files(Machine)
    case doctor(Machine)

    var id: String {
        switch self {
        case .activity: "activity"
        case .files(let machine): "files-" + machine.id
        case .doctor(let machine): "doctor-" + machine.id
        }
    }
}

enum SettingsPage: Hashable {
    case general, execution, agent, system
}

struct AgentPreferences: Decodable, Sendable {
    let agent: Planner
    let model: String?
    let source: String
    let models: [String]
    let effort: String
    let levels: [String]

    static func effortLabel(_ raw: String) -> String {
        switch raw {
        case "default": L("Default")
        case "low": L("Low")
        case "medium": L("Medium")
        case "high": L("High")
        case "xhigh": L("Extra high")
        case "max": L("Maximum")
        default: raw
        }
    }
}

struct UsageReport: Decodable, Sendable {
    struct Usage: Decodable, Sendable {
        let input: Int64
        let output: Int64
        let cachedInput: Int64
    }

    struct Pool: Decodable, Sendable {
        let pool: String
        let availability: String
        let windows: [Window]
        struct Window: Decodable, Sendable {
            let window: String
            let resetsMs: Int64?
            let usedPct: Double?
        }
    }

    let byAgent: [String: Usage]
    let pools: [Pool]
}

struct Diagnostics: Decodable, Sendable {
    struct Storage: Decodable, Sendable {
        let allocatedBytes: Int64
        let resultsBytes: Int64
        let snapshotsBytes: Int64
        let files: Int
        let partial: Bool
    }
    struct Jobs: Decodable, Sendable {
        let active: Int
        let failed: Int
        let unknown: Int
    }
    let storage: Storage
    let jobs: Jobs
    let version: String
}

struct ServiceStatus: Decodable, Sendable {
    let running: Bool
    let definition: String
}

struct NodeStatus: Decodable, Sendable {
    let version: String?
    let state: String
    let endpoint: String
    let job: String?
}

struct ProjectList: Decodable, Sendable {
    struct Project: Decodable, Identifiable, Sendable {
        let name: String
        let path: String
        var id: String { path }
    }
    let projects: [Project]
}

struct Checkup: Decodable, Sendable {
    struct Device: Decodable, Sendable {
        let available: Bool
        let endpoint: String
        let capabilities: ProgramList.Capabilities?
        let readyForReview: Bool?
    }
    let devices: [Device]
}

struct ActivityFeed: Decodable, Sendable {
    let items: [Entry]
    let unavailable: [String]

    struct Entry: Decodable, Identifiable, Sendable {
        let kind: String
        let id: String
        let mission: String
        let device: String?
        let grant: String?
        let state: String
        let updatedMs: Int64
        let completed: Int?
        let stages: Int?
        let artifactCount: Int?
        let artifacts: [Output]?

        struct Output: Decodable, Sendable {
            let stage: String
            let name: String
            let size: Int
            let digest: String
        }

        var key: String { [kind, device ?? "", mission, id].joined(separator: "/") }
        var updated: Date { Date(timeIntervalSince1970: Double(updatedMs) / 1000) }

        var title: String {
            switch kind {
            case "pipeline": L("Pipeline")
            case "matrix": L("Matrix")
            case "task": L("Task")
            default: kind
            }
        }
    }
}

struct SharePage: Decodable, Sendable {
    let device: String
    let share: String
    let manifest: String
    let files: [File]
    let nextOffset: Int?

    struct File: Decodable, Identifiable, Sendable {
        let path: String
        let digest: String
        let size: Int
        var id: String { path }
        var inline: Bool { (0...131072).contains(size) }
    }
}

struct SharedContent: Decodable, Sendable {
    let device: String
    let share: String
    let manifest: String
    let path: String
    let digest: String
    let size: Int
    let encoding: String
    let content: String
    var data: Data? {
        switch encoding {
        case "utf-8": Data(content.utf8)
        case "base64": Data(base64Encoded: content)
        default: nil
        }
    }
}

extension SundancerBackend {
    func preferences(for provider: Planner) async throws -> AgentPreferences {
        let value: AgentPreferences = try await cli(["personal", "preferences", "--agent", provider.rawValue])
        guard value.agent == provider else { throw BackendError(L("Could not save the model.")) }
        return value
    }

    func setModel(_ id: String, for provider: Planner) async throws {
        struct Model: Decodable { let agent: String; let model: String? }
        let rows: [Model] = try await cli(["model", provider.rawValue, "--", id])
        guard let row = rows.first, row.agent == provider.rawValue, (row.model ?? "default") == id else {
            throw BackendError(L("Could not save the model."))
        }
    }

    func setEffort(_ level: String, for provider: Planner) async throws {
        struct Level: Decodable { let agent: String; let effort: String }
        let rows: [Level] = try await cli(["effort", provider.rawValue, level])
        guard let row = rows.first, row.agent == provider.rawValue, row.effort == level else {
            throw BackendError(L("Could not save reasoning effort."))
        }
    }

    func rename(_ machine: Machine, to name: String) async throws {
        struct Alias: Decodable { let device: String; let name: String }
        let value: Alias = try await cli(["personal", "name", machine.id, "--", name])
        guard value.device == machine.id, value.name == name else {
            throw BackendError(L("Could not rename the device."))
        }
    }

    func doctor(_ machine: Machine) async throws -> Checkup.Device {
        let report: Checkup = try await cli(["doctor", "--device", machine.id])
        guard let device = report.devices.first(where: { $0.endpoint == machine.id }) else {
            throw BackendError(L("Device identity mismatch."))
        }
        return device
    }

    func activity() async throws -> ActivityFeed {
        try await cli(["activity", "--limit", "50"])
    }

    func activityJob(_ item: ActivityFeed.Entry, on machine: Machine) async throws -> Job {
        guard item.kind == "task", item.device == machine.id else {
            throw BackendError(L("Device identity mismatch."))
        }
        let receipt: Receipt = try await call("task_status", [
            "device": machine.id, "mission": item.mission, "task": item.id
        ])
        return try Job(activity: item, machine: machine, receipt: receipt)
    }

    func pipelineResult(_ item: ActivityFeed.Entry, file: ActivityFeed.Entry.Output) async throws -> VerifiedResult {
        let result: VerifiedResult = try await call("read_pipeline_result", [
            "id": item.id, "stage": file.stage, "name": file.name
        ])
        guard result.digest == file.digest && result.name == file.name else {
            throw BackendError(L("The result does not match its receipt."))
        }
        return result
    }

    func files(on machine: Machine, share: String, offset: Int = 0) async throws -> SharePage {
        let page: SharePage = try await cli([
            "task", "--device", machine.id, "files", "--offset", String(offset), "--", share
        ])
        guard page.device == machine.id, page.share == share,
              page.nextOffset.map({ $0 > offset && $0 == offset + page.files.count }) ?? true else {
            throw BackendError(L("This file list has changed. Reopen the share."))
        }
        return page
    }

    func read(_ file: SharePage.File, from page: SharePage) async throws -> SharedContent {
        let result: SharedContent = try await cli([
            "task", "--device", page.device, "read-file", "--", page.share, file.path
        ])
        guard result.device == page.device, result.share == page.share, result.manifest == page.manifest,
              result.path == file.path, result.size == file.size, result.digest == file.digest,
              result.data?.count == file.size else {
            throw BackendError(L("This file has changed. Reopen the share."))
        }
        return result
    }
}

@Observable @MainActor
final class Desktop {
    private let backend = SundancerBackend()
    private var revision = 0
    var panel: DesktopPanel?
    var settings: SettingsPage = .general
    var settingsAgent: Planner = .codex
    var expandedDevice: String?
    var showSearch = false
    var search = ""
    var pairing = false
    private(set) var projects: [ProjectList.Project] = []
    private let defaults: UserDefaults?
    private var deviceIcons: [String: String]
    func icon(for device: Machine) -> DeviceIcon {
        deviceIcons[device.id].flatMap(DeviceIcon.init(rawValue:)) ?? .suggested(for: device)
    }

    func setIcon(_ icon: DeviceIcon?, for device: Machine) {
        deviceIcons[device.id] = icon?.rawValue
        defaults?.set(deviceIcons, forKey: "deviceIcons")
    }

    func hasCustomIcon(for device: Machine) -> Bool {
        deviceIcons[device.id] != nil
    }

    var planner: Planner {
        didSet { defaults?.set(planner.rawValue, forKey: "defaultPlanner") }
    }
    init(defaults: UserDefaults? = .standard) {
        self.defaults = defaults
        deviceIcons = defaults?.dictionary(forKey: "deviceIcons") as? [String: String] ?? [:]
        planner = Planner(rawValue: defaults?.string(forKey: "defaultPlanner") ?? "") ?? .codex
    }

    private(set) var configurations: [Planner: AgentPreferences] = [:]
    var preferences: AgentPreferences? { configurations[planner] }
    private(set) var saving = false
    private var preferencesErrors: [Planner: String] = [:]
    var preferenceError: String? { preferencesErrors[planner] }
    func error(for agent: Planner) -> String? { preferencesErrors[agent] }

    func refresh() async {
        async let roots: ProjectList? = try? backend.cli(["project", "list"])
        await refreshPreferences()
        projects = await roots?.projects ?? []
    }

    private func refreshPreferences() async {
        revision += 1
        let requested = revision
        for provider in Planner.allCases {
            do {
                let value = try await backend.preferences(for: provider)
                guard requested == revision else { return }
                configurations[provider] = value
                preferencesErrors[provider] = nil
            } catch {
                if requested == revision && !Task.isCancelled { preferencesErrors[provider] = error.localizedDescription }
            }
        }
    }

    func change(for agent: Planner? = nil, model: String? = nil, effort: String? = nil) async {
        guard !saving else { return }
        let provider = agent ?? planner
        saving = true
        defer { saving = false }
        do {
            if let model { try await backend.setModel(model, for: provider) }
            if let effort { try await backend.setEffort(effort, for: provider) }
            await refreshPreferences()
        } catch { preferencesErrors[provider] = error.localizedDescription }
    }
}
