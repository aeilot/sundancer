import CryptoKit
import Foundation

extension Job {
    var displayPrompt: String { prompt.isEmpty ? program?.name ?? L("Task") : prompt }

    /// A verbatim shell command or program name may already be the user's message.
    /// Activity opens without that message, so it always needs the original text.
    func executionDetail(showingPrompt: Bool) -> String? {
        guard let text = command?.script ?? program?.name else { return nil }
        return showingPrompt && text.utf8.elementsEqual(displayPrompt.utf8) ? nil : text
    }

    var elapsedText: String? {
        guard let receipt, receipt.terminal, let ms = receipt.metrics.elapsedMs else { return nil }
        if ms < 1000 { return "\(ms) ms" }
        return (Double(ms) / 1000).formatted(.number.precision(.fractionLength(1))) + " s"
    }

    var shortOutput: Receipt.Artifact? {
        guard let receipt, receipt.terminal, receipt.state == "succeeded" else { return nil }
        return receipt.artifacts.first { $0.name == "stdout.txt" && (1...8192).contains($0.size) }
    }
}

extension Logs {
    /// Personal runs capture the same stdout in both the log tail and the file.
    /// Keep real differences, including leading spaces in code and indented data.
    func additionalOutput(beside preview: VerifiedResult?) -> String? {
        let output = stdout.trimmingCharacters(in: .newlines)
        guard !output.isEmpty else { return nil }
        if let preview, preview.encoding == "utf-8" {
            let visible = preview.content.trimmingCharacters(in: .newlines)
            if visible == output || (preview.name == "stdout.txt" && visible.hasSuffix(output)) { return nil }
        }
        return output
    }
}

/// Only verified short text from the user's own task history is eligible.
/// This is a disposable local cache. Neither the CLI nor an agent reads it.
@MainActor
final class OutputPreviews {
    private let directory: URL
    private var pending: [URL: Task<VerifiedResult, Error>] = [:]
    private var eligible: Set<URL> = []

    init(directory: URL) {
        self.directory = directory
    }

    func update(_ jobs: [Job]) {
        let keep = jobs.lazy.filter { $0.command != nil && $0.shortOutput != nil }.prefix(64)
        eligible = Set(keep.compactMap { self.location(for: $0) })
        let manager = FileManager.default
        if let files = try? manager.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil) {
            for file in files where !eligible.contains(file) && file.pathExtension == "txt" &&
                    file.deletingPathExtension().lastPathComponent.count == 64 &&
                    file.deletingPathExtension().lastPathComponent.allSatisfy(\.isHexDigit) {
                try? manager.removeItem(at: file)
            }
        }
    }

    private func location(for job: Job) -> URL? {
        guard let file = job.shortOutput, let receipt = job.receipt else { return nil }
        let key = [job.machine.id, job.mission, job.id, receipt.attemptId, file.digest].joined(separator: "\0")
        return directory.appendingPathComponent(Self.hash(Data(key.utf8)) + ".txt")
    }

    private static func hash(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    func cached(for job: Job) -> VerifiedResult? {
        guard let file = job.shortOutput, let url = location(for: job), eligible.contains(url),
              let data = try? Data(contentsOf: url), data.count == file.size,
              Self.hash(data) == file.digest, let text = String(data: data, encoding: .utf8) else { return nil }
        return VerifiedResult(name: file.name, digest: file.digest, encoding: "utf-8", content: text)
    }

    func read(_ artifact: Receipt.Artifact, for job: Job, using backend: SundancerBackend) async throws -> VerifiedResult {
        guard artifact.name == "stdout.txt", artifact.digest == job.shortOutput?.digest,
              let url = location(for: job), eligible.contains(url) else {
            return try await backend.result(artifact, on: job)
        }
        if let preview = cached(for: job) { return preview }
        if let existing = pending[url] { return try await existing.value }
        // The notification, the grouped result and an expanded step can ask
        // for this preview together. They must all await the same verification.
        let task = Task {
            let result = try await backend.result(artifact, on: job)
            if result.encoding == "utf-8" {
                let bytes = Data(result.content.utf8)
                guard bytes.count == artifact.size, Self.hash(bytes) == artifact.digest else {
                    throw BackendError(L("The result does not match its receipt."))
                }
            }
            return result
        }
        pending[url] = task
        defer { pending[url] = nil }
        let result = try await task.value
        guard result.encoding == "utf-8" else { return result }
        let data = Data(result.content.utf8)
        if eligible.contains(url) {
            do {
                try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true,
                                                        attributes: [.posixPermissions: 0o700])
                try data.write(to: url, options: .atomic)
                try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
            } catch {
                // A full or read-only cache must not hide verified output.
            }
        }
        return result
    }
}
