// Driven by dev/v1/macos.py. Use the app's actual state machine and helper
// with disposable identities, local sockets and tool-free provider fixtures.
import AppKit
import Foundation

@main
@MainActor
struct Workflow {
    static func wait(_ label: String, until ready: () -> Bool) async throws {
        let cutoff = ContinuousClock.now + .seconds(20)
        while !ready() {
            guard ContinuousClock.now < cutoff else { throw BackendError("Timeout: " + label) }
            try await Task.sleep(for: .milliseconds(50))
        }
    }

    private static func verifyIcons(_ machine: Machine) {
        let suite = "top.aeilot.sundancer.tests." + UUID().uuidString
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        let desktop = Desktop(defaults: defaults)
        precondition(desktop.icon(for: machine) == .processor && !desktop.hasCustomIcon(for: machine))
        let renamed = Machine(device: machine.id, alias: "@changed", local: false)
        let unrelated = Machine(device: String(repeating: "0", count: 64), alias: machine.alias, local: false)
        for icon in DeviceIcon.allCases {
            precondition(NSImage(systemSymbolName: icon.symbol, accessibilityDescription: nil) != nil, icon.symbol)
            desktop.setIcon(icon, for: machine)
            let reopened = Desktop(defaults: defaults)
            precondition(reopened.icon(for: renamed) == icon && reopened.hasCustomIcon(for: renamed))
            precondition(!reopened.hasCustomIcon(for: unrelated))
        }
        desktop.setIcon(nil, for: renamed)
        precondition(Desktop(defaults: defaults).icon(for: machine) == .processor)
    }

    static func main() async throws {
        let root = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
        let env = ProcessInfo.processInfo.environment
        precondition(env["SUNDANCER_CODEX_BIN"] == root.appendingPathComponent("fixture").path)
        precondition(env["SUNDANCER_CLAUDE_BIN"] == root.appendingPathComponent("claude").path)
        precondition(env["SUNDANCER_HOME"] == root.appendingPathComponent("mac").path)
        if CommandLine.arguments.contains("--retry") {
            let app = Workspace(historyDirectory: root.appendingPathComponent("retry-history"))
            app.notices = false
            await app.refresh()
            let remote = app.machines.first { !$0.local }!
            precondition(app.connectionErrors[remote.id] != nil && app.trustedMachines.count == 1)
            app.prompt = "在远端生成数字，然后在本地加起来"
            app.send()
            try await wait("newly reachable peer") { app.draft?.loading == false }
            precondition(app.connectionErrors[remote.id] == nil && app.trustedMachines.count == 2)
            precondition(app.draft?.flow?.targets.first?.id == remote.id && app.draft?.countdown == nil,
                         app.draft?.error ?? "missing recovered device")
            app.closeDraft()
            print("Verified recovery when the initial inventory missed a peer.")
            return
        }
        let folder = root.appendingPathComponent("history")
        let app = Workspace(historyDirectory: folder)
        app.notices = false
        await app.refresh()
        precondition(app.error == nil && app.machines.count == 2, app.error ?? "missing peer")
        let local = app.local!
        let remote = app.machines.first { !$0.local }!
        verifyIcons(remote)
        let arch = Machine(device: remote.id, alias: "@arch", local: false)
        for prompt in ["Show the CPU arch", "What is my arch?", "在这台 Mac 上查看 arch"] {
            let resolved = try Fleet.target(in: prompt, devices: [local, arch], selected: local)
            precondition(resolved == local, prompt)
        }
        for prompt in ["在 arch 上查看版本", "在arch上执行测试", "run on arch", "在 @arch 上运行"] {
            let resolved = try Fleet.target(in: prompt, devices: [local, arch], selected: local)
            precondition(resolved == arch, prompt)
        }
        precondition(!app.automatic && app.selected == local && app.section == .jobs)
        precondition(app.catalogs[remote.id]?.capabilities.personal != nil)
        precondition(app.catalogs[local.id]?.choices.map(\.name) == ["ci/syntax"])
        precondition(app.machines.map(\.id).count == Set(app.machines.map(\.id)).count)
        let desktop = app.desktop
        await desktop.refresh()
        precondition(desktop.preferences?.models.contains("default") == true)
        await desktop.change(model: "fixture-model")
        precondition(desktop.preferences?.model == "fixture-model", desktop.preferenceError ?? "model")
        await desktop.change(effort: "medium")
        precondition(desktop.preferences?.effort == "medium", desktop.preferenceError ?? "effort")
        let checkup = try await app.backend.doctor(remote)
        precondition(checkup.available && checkup.endpoint == remote.id)
        let node: NodeStatus = try await app.backend.cli(["node", "status"])
        let diag: Diagnostics = try await app.backend.cli(["diagnostics"])
        let quota: UsageReport = try await app.backend.cli(["quota", "show"])
        precondition(node.endpoint == local.id && diag.version == node.version && quota.byAgent.isEmpty)
        let firstPage = try await app.backend.files(on: remote, share: env["TEST_SHARE"]!)
        precondition(firstPage.files.count == 50 && firstPage.nextOffset == 50)
        let secondPage = try await app.backend.files(on: remote, share: firstPage.share, offset: firstPage.nextOffset!)
        precondition(secondPage.files.count == 1 && secondPage.manifest == firstPage.manifest)
        let bytes = try await app.backend.read(secondPage.files[0], from: secondPage)
        precondition(bytes.data == Data("verified 50\n".utf8))
        let feed = try await app.backend.activity()
        let entry = feed.items.first { $0.id == "terminal-job" }!
        let recovered = try await app.backend.activityJob(entry, on: remote)
        precondition(recovered.receipt?.state == "succeeded" && app.jobs.isEmpty)
        let output = try await app.backend.result(recovered.receipt!.artifacts.first!, on: recovered)
        precondition(output.content == "terminal\n")
        try await app.backend.rename(remote, to: "lab")
        await app.refresh()
        precondition(app.machines.first { $0.id == remote.id }?.alias == "@lab")
        try await app.backend.rename(remote, to: "studio")
        await app.refresh()
        let decoder = JSONDecoder()
        let old = try decoder.decode(ProgramList.Capabilities.self, from: Data(
            #"{"os":"linux","arch":"x86_64","version":"1.7.3"}"#.utf8
        ))
        let restricted = try decoder.decode(ProgramList.Capabilities.self, from: Data(
            #"{"os":"linux","arch":"x86_64","personal":null}"#.utf8
        ))
        precondition(!old.supportsPersonal && restricted.supportsPersonal && restricted.personal == nil)

        app.mode = .shell
        app.prompt = "private shell input"
        app.section = .sessions
        precondition(app.prompt.isEmpty)
        app.section = .jobs
        app.mode = .prompt
        precondition(app.autoSelect)
        for invalid in ["在 @missing 上执行", "在本机和 @missing 上运行"] {
            app.prompt = invalid
            app.send()
            precondition(app.error != nil && app.draft == nil && app.jobs.isEmpty)
        }
        app.prompt = "在这台 Mac 上检查脚本语法"
        app.send()
        try await wait("program proposal") { app.draft?.loading == false }
        guard case .program(let program) = app.draft?.action else {
            throw BackendError(app.draft?.error ?? "no proposal")
        }
        precondition(app.jobs.isEmpty && program.name == "ci/syntax")
        await app.confirm()
        try await wait("local grant") { app.jobs.first?.receipt?.terminal == true }
        let localJob = app.jobs[0]
        precondition(localJob.executionDetail(showingPrompt: true) == program.name)
        let picker = Draft(prompt: "", machine: local, directory: nil, mode: .program, threadID: nil)
        let picked = Job(draft: picker, action: .program(program))
        precondition(picked.displayPrompt == program.name && picked.executionDetail(showingPrompt: true) == nil)
        precondition(picked.executionDetail(showingPrompt: false) == program.name)
        let check = localJob.receipt!.artifacts[0]
        let result = try await app.backend.result(check, on: localJob)
        precondition(result.content == "syntax OK\n")
        let destination = root.appendingPathComponent("download")
        try await app.backend.fetch(localJob, into: destination)
        let saved = try Data(contentsOf: destination.appendingPathComponent(check.name))
        precondition(saved == Data(result.content.utf8))
        app.discuss(localJob)
        let linkedID = app.conversationID
        app.section = .jobs
        app.discuss(localJob)
        precondition(app.conversationID == linkedID && app.conversations.count == 1 && app.timeline.count == 1)
        app.quoteOutput(localJob, text: result.content, inSession: true)
        precondition(app.quote?.text == result.content)
        app.prompt = "检查结果怎么样？"
        app.send()
        try await wait("discussion") { app.draft == nil }
        precondition(app.currentThread?.messages.last?.text == "语法检查通过。")
        precondition(app.quote == nil && app.currentThread?.messages.contains { $0.text == result.content } == false)
        precondition(app.jobs.count == 1 && app.prompt.isEmpty)

        app.section = .jobs
        app.automatic = true
        app.prompt = "在 @studio 上查看系统"
        app.send()
        try await wait("changed target") { app.draft?.loading == false }
        precondition(app.autoSelect && app.draft?.machine == remote && app.draft?.countdown == nil)
        app.closeDraft()
        app.selectedID = remote.id
        app.automatic = true
        app.section = .sessions
        app.conversationID = nil
        app.prompt = "查看系统"
        app.send()
        try await wait("conversation review") { app.draft?.loading == false }
        precondition(app.draft?.countdown == nil && app.draft?.action != nil)
        precondition(app.currentThread?.messages.isEmpty == true)
        app.closeDraft()
        precondition(app.conversations.count == 1)
        app.section = .jobs
        app.prompt = "查看系统"
        app.send()
        try await wait("automatic review") { app.draft?.countdown != nil }
        app.pauseAutomatic()
        precondition(app.draft?.countdown == nil && app.jobs.count == 1)
        app.closeDraft()
        app.prompt = "查看系统"
        app.send()
        try await wait("automatic run") { app.jobs.count == 2 && app.jobs[0].receipt?.terminal == true }
        let auto = app.jobs[0]
        precondition(auto.machine == remote && auto.receipt?.state == "succeeded")
        let command = auto.command!
        precondition(auto.executionDetail(showingPrompt: true) == command.script && auto.elapsedText != nil)
        let direct = Draft(prompt: command.script, machine: remote, directory: nil, mode: .shell, threadID: nil)
        let directJob = Job(draft: direct, action: .command(command))
        precondition(directJob.executionDetail(showingPrompt: true) == nil && directJob.elapsedText == nil)
        precondition(directJob.executionDetail(showingPrompt: false) == command.script)
        let logs = try await app.backend.logs(auto)
        precondition(logs.stdout == "studio\n" && logs.stderr == "diagnostic\n")
        try await wait("background output preview") { app.previews?.cached(for: auto) != nil }
        let preview = app.previews!.cached(for: auto)!
        precondition(preview.content == "studio\n" && logs.additionalOutput(beside: preview) == nil)
        precondition(logs.additionalOutput(beside: nil) == "studio")
        precondition(Logs(stdout: "other\n", stderr: "").additionalOutput(beside: preview) == "other")
        precondition(Logs(stdout: "dio\n", stderr: "").additionalOutput(beside: preview) == nil)
        precondition(app.previews?.cached(for: localJob) == nil)
        let cache = folder.appendingPathComponent("top.aeilot.sundancer/Previews/" + local.id)
        let files = try FileManager.default.contentsOfDirectory(at: cache, includingPropertiesForKeys: nil)
        precondition(files.count == 1)
        let attributes = try FileManager.default.attributesOfItem(atPath: files[0].path)
        precondition(attributes[.posixPermissions] as? Int == 0o600)
        try Data("edited\n".utf8).write(to: files[0])
        precondition(app.previews?.cached(for: auto) == nil)
        let refreshed = try await app.result(auto.shortOutput!, on: auto)
        precondition(refreshed.content == logs.stdout)

        // Each clarification is a reply in the timeline, never a blocking proposal.
        for text in ["前一条任务成功了吗？", "再看看"] {
            app.prompt = text
            app.send()
            try await wait("follow-up") { app.draft == nil || app.draft?.error != nil }
            precondition(app.draft == nil, app.draft?.error ?? "blocked answer")
        }
        precondition(app.timeline.count == 4 && app.jobs.count == 2)
        precondition(app.timeline[0].matches("语法") && app.timeline[1].matches(auto.id))
        precondition(app.timeline[2].matches("上一条任务成功了") && app.timeline[3].matches("哪一项"))
        app.prompt = "本机独立问题"
        app.send()
        try await wait("different target") { app.draft == nil || app.draft?.error != nil }
        precondition(app.draft == nil && app.timeline.count == 5)
        app.selectedID = remote.id
        app.mode = .shell
        precondition(app.prompt == "private shell input")
        app.prompt = "printf 'running\\n'; sleep 30"
        app.send()
        try await wait("remote running") { app.jobs.count == 3 && app.jobs[0].receipt?.state == "running" }
        let restored = Workspace(historyDirectory: folder)
        restored.notices = false
        await restored.refresh()
        precondition(restored.jobs.count == 3 && restored.conversations.count == 1)
        precondition(restored.timeline.count == 6 && restored.timeline[3].matches("哪一项"))
        precondition(restored.previews?.cached(for: auto)?.content == logs.stdout)
        precondition(restored.automatic && restored.jobs[0].id == app.jobs[0].id)
        await restored.cancel(restored.jobs[0])
        try await wait("cancelled") { restored.jobs[0].receipt?.state == "cancelled" }
        await restored.desktop.refresh()
        restored.desktop.settingsAgent = .claude
        precondition(restored.planner == .codex && restored.automatic)
        precondition(!restored.automaticEnabled(on: local, for: .claude))
        restored.setAutomatic(true, on: local, for: .claude)
        precondition(restored.automaticEnabled(on: local, for: .claude))
        precondition(!restored.automaticEnabled(on: remote, for: .claude))
        restored.setAutomatic(false, on: local, for: .claude)
        precondition(restored.automatic && restored.automaticEnabled(on: local, for: .codex))
        restored.desktop.planner = .claude
        precondition(!restored.automatic && restored.desktop.preferences?.agent == .claude)
        await restored.desktop.change(model: "sonnet", effort: "medium")
        precondition(restored.desktop.preferences?.model == "sonnet")
        precondition(restored.desktop.configurations[.codex]?.model == "fixture-model")
        restored.prompt = "Claude 本机检查"
        restored.send()
        try await wait("Claude proposal") { restored.draft?.loading == false }
        precondition(restored.draft?.summary == "Claude 任务。", restored.draft?.error ?? "wrong agent")
        precondition(restored.draft?.countdown == nil && restored.jobs.count == 3)
        await restored.confirm()
        try await wait("Claude run") { restored.jobs.first?.receipt?.terminal == true }
        let claudeJob = restored.jobs[0]
        precondition(claudeJob.planner == .claude)
        let response = try await restored.backend.result(claudeJob.receipt!.artifacts[0], on: claudeJob)
        precondition(response.content == "claude\n")
        restored.discuss(claudeJob)
        restored.desktop.planner = .codex
        precondition(restored.planner == .claude)
        restored.prompt = "Claude 本机检查"
        restored.send()
        try await wait("pinned Claude thread") { restored.draft == nil || restored.draft?.error != nil }
        precondition(restored.currentThread?.messages.last?.text == "Claude 对话。")
        restored.section = .jobs
        precondition(restored.automatic && restored.planner == .codex)
        let opened = Workspace(historyDirectory: folder)
        opened.notices = false
        await opened.refresh()
        precondition(opened.conversations.first?.agent == .claude && opened.jobs.first?.planner == .claude)
        let before = opened.timeline.map(\.id)
        opened.selectedID = remote.id
        opened.openSession()
        opened.prompt = "查看系统"
        opened.send()
        try await wait("inline session proposal") { opened.draft?.loading == false }
        precondition(opened.currentThread?.messages.isEmpty == true && opened.draft?.action != nil)
        await opened.confirm()
        try await wait("inline session result") { opened.jobs[0].receipt?.terminal == true }
        precondition(opened.section == .sessions && opened.currentThread?.messages.count == 2)
        precondition(opened.currentThread?.messages.last?.taskID == opened.jobs[0].id)
        precondition(opened.timeline.map(\.id) == before)
        opened.section = .jobs
        opened.selectedID = local.id
        opened.quoteOutput(auto, text: "test", inSession: false)
        precondition(opened.selected?.id == remote.id && opened.selectedID == local.id)
        opened.quote = nil
        precondition(opened.selected == local)
        opened.quoteOutput(auto, text: String(repeating: "a", count: 2030), inSession: false)
        precondition(!opened.willAutoRun && opened.quote?.text.count == 2_000)
        opened.prompt = "请在本机运行"
        opened.send()
        precondition(opened.error != nil && opened.draft == nil && opened.quote != nil)
        opened.prompt = "根据引用检查"
        opened.send()
        try await wait("quoted suggestion") { opened.draft?.loading == false }
        precondition(opened.draft?.action != nil && opened.draft?.countdown == nil && opened.quote == nil)
        opened.closeDraft(edit: true)
        precondition(opened.quote?.text.count == 2_000 && opened.prompt == "根据引用检查")
        opened.quote = nil
        precondition(opened.willAutoRun)
        try await exerciseFlow(root: root, local: local, remote: remote)
        print("Verified trusted routing and handoff, continuous tasks, sessions, Codex and Claude, TUI, icons, shares, logs and recovery.")
    }

    static func exerciseFlow(root: URL, local: Machine, remote: Machine) async throws {
        let folder = root.appendingPathComponent("flow-history")
        let app = Workspace(historyDirectory: folder)
        app.notices = false
        await app.refresh()
        precondition(app.autoSelect && app.trustedMachines.count == 2)
        for prompt in ["不得猜测陌生设备", "请在这台 Mac 和 @studio 上执行"] {
            app.prompt = prompt
            app.send()
            try await wait("reject targets") { app.draft?.loading == false }
            precondition(app.draft?.error != nil && app.draft?.canRun == false && app.timeline.isEmpty)
            app.closeDraft()
        }

        app.prompt = "自动选择远端"
        app.send()
        try await wait("auto-select one") { app.draft?.loading == false }
        precondition(app.draft?.machine.id == remote.id && app.draft?.canRun == true && app.draft?.countdown == nil)
        app.closeDraft()
        app.setAutomatic(true, on: local)
        app.prompt = "在这台 Mac 和 @studio 上各自输出系统名"
        app.send()
        try await wait("parallel proposal") { app.draft?.loading == false }
        guard let parallel = app.draft?.flow else { throw BackendError(app.draft?.error ?? "missing parallel plan") }
        precondition(parallel.levels == [[0, 1]] && parallel.route.contains("+") && app.draft?.countdown == nil)
        await app.confirm()
        try await wait("parallel receipts") { app.flows.first?.status?.terminal == true }
        precondition(app.flows[0].state == "succeeded" && app.timeline.count == 1 && app.jobs.isEmpty)

        app.setAutomatic(true, on: remote)
        app.prompt = "先本地生成再传到远端"
        app.send()
        try await wait("manual outbound") { app.draft?.loading == false }
        precondition(app.draft?.flow?.sendsFilesToRemote == true && app.draft?.countdown == nil)
        app.closeDraft()
        app.prompt = "在远端生成数字，然后在本地加起来"
        app.send()
        try await wait("group countdown") { app.draft?.countdown != nil }
        app.setAutomatic(false, on: local)
        precondition(app.draft?.countdown == nil && app.flows.count == 1)
        app.closeDraft(edit: true)
        app.setAutomatic(true, on: local)
        app.send()
        try await wait("flow approved") { app.flows.count == 2 }
        try await wait("dependency output") { app.flows[0].status?.terminal == true }
        let flow = app.flows[0]
        precondition(flow.state == "succeeded" && flow.completed == 2 && flow.jobs.count == 2)
        precondition(flow.activeSteps.isEmpty)
        try flow.validateStored(for: local.id)
        do {
            try flow.validateStored(for: remote.id)
            preconditionFailure("Accepted a flow under a different controller")
        } catch is BackendError {}
        precondition(flow.plan.outputs == [1] && flow.plan.route == remote.name + "  →  " + local.name)
        let job = flow.jobs[1]
        let output = try await app.result(job.shortOutput!, on: job)
        precondition(output.content == "14\n" && app.timeline.count == 2 && app.timeline[1].matches("计算总和"))
        app.prompt = "刚才的两步成功了吗"
        app.send()
        try await wait("flow follow-up") { app.draft == nil || app.draft?.error != nil }
        precondition(app.timeline.last?.matches("两步都已完成") == true, app.draft?.error ?? "missing follow-up")
        let reopened = Workspace(historyDirectory: folder)
        await reopened.refresh()
        precondition(reopened.timeline.count == 3 && reopened.flows[0].id == flow.id && reopened.jobs.isEmpty)
        precondition(reopened.previews?.cached(for: job)?.content == "14\n")
        reopened.setAutomatic(false, on: local)
        reopened.prompt = "本机检查脚本并让 @studio 查看版本"
        reopened.send()
        try await wait("registered program and command") { reopened.draft?.loading == false }
        precondition(reopened.draft?.flow?.programs?[0]?.name == "ci/syntax", reopened.draft?.error ?? "missing program")
        await reopened.confirm()
        try await wait("mixed task") { reopened.flows.first?.id != flow.id && reopened.flows.first?.status?.terminal == true }
        let mixed = reopened.flows[0]
        precondition(mixed.state == "succeeded" && mixed.jobs[0].mission == "ci" && mixed.jobs[1].mission == "personal")
        let reloaded = try JSONDecoder().decode(FlowRun.self, from: JSONEncoder().encode(mixed))
        try reloaded.validateStored(for: local.id)
        let syntax = try await reopened.result(mixed.jobs[0].receipt!.artifacts[0], on: mixed.jobs[0])
        precondition(syntax.content == "syntax OK\n")
    }
}
