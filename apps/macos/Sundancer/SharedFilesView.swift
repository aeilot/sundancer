import SwiftUI

struct SharedFilesView: View {
    let workspace: Workspace
    let machine: Machine
    @State private var share = ""
    @State private var page: SharePage?
    @State private var files: [SharePage.File] = []
    @State private var selected: SharedContent?
    @State private var error: String?
    @State private var busy = false

    var body: some View {
        VStack(spacing: 0) {
            PanelHeader(title: L("Shared files") + " · " + machine.name, busy: busy,
                        back: selected == nil ? nil : { selected = nil; error = nil },
                        refresh: page == nil || selected != nil ? nil : { Task { await load() } })
            if let error {
                Text(error).foregroundStyle(Color.sun).textSelection(.enabled).padding(.bottom, 8)
            }
            if let selected {
                VStack(alignment: .leading, spacing: 12) {
                    HStack {
                        Label(selected.path, systemImage: "doc.text").lineLimit(1).truncationMode(.middle)
                        Spacer()
                        if selected.encoding == "utf-8" { CopyButton(text: selected.content) }
                        Button(L("Save as…")) { save(selected) }
                    }
                    FilePreview(encoding: selected.encoding, content: selected.content)
                    Spacer()
                    Label(L("Verified"), systemImage: "checkmark.shield")
                        .font(.callout).foregroundStyle(.secondary).help(selected.digest)
                }.padding(.horizontal, 20).padding(.bottom, 18)
            } else {
                HStack {
                    TextField(L("Share ID"), text: $share).textFieldStyle(.roundedBorder)
                        .onSubmit { Task { await load() } }
                        .onChange(of: share) {
                            page = nil
                            files = []
                            error = nil
                        }
                    Button(L("Open")) { Task { await load() } }.disabled(key.isEmpty)
                }.padding(.horizontal, 20).disabled(busy)
                if page == nil && !busy {
                    ContentUnavailableView {
                        Label(L("Open a shared snapshot"), systemImage: "folder.badge.person.crop")
                    } description: {
                        Text(L("Enter a share ID from this device. Only files shared with this Mac are visible."))
                    }
                } else {
                    ScrollView {
                        LazyVStack(spacing: 0) {
                            ForEach(files) { file in
                                Button { Task { await preview(file) } } label: {
                                    HStack {
                                        Image(systemName: "doc").foregroundStyle(.secondary)
                                        Text(file.path).lineLimit(1).truncationMode(.middle)
                                        Spacer()
                                        Text(ByteCountFormatter.string(fromByteCount: Int64(file.size), countStyle: .file))
                                            .foregroundStyle(.secondary)
                                        Image(systemName: "chevron.right").font(.caption).foregroundStyle(.tertiary)
                                    }.padding(.vertical, 10).contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .disabled(!file.inline || busy)
                                Divider()
                            }
                            if let offset = page?.nextOffset {
                                Button(L("Load more")) { Task { await load(offset: offset) } }
                                    .disabled(busy).padding()
                            }
                        }.padding(.horizontal, 20).padding(.vertical, 10)
                    }
                    Text(L("Preview and save files up to 128 KiB.")).font(.caption).foregroundStyle(.secondary).padding(.bottom)
                }
            }
        }
        .frame(width: 540, height: 400)
        .background(Color.canvas)
    }

    private var key: String { share.trimmingCharacters(in: .whitespacesAndNewlines) }

    private func load(offset: Int = 0) async {
        guard !busy && !key.isEmpty else { return }
        busy = true
        defer { busy = false }
        error = nil
        if offset == 0 {
            files = []
            page = nil
        }
        do {
            let next = try await workspace.backend.files(on: machine, share: key, offset: offset)
            guard offset == 0 || (page?.manifest == next.manifest && page?.nextOffset == offset) else {
                throw BackendError(L("This file list has changed. Reopen the share."))
            }
            page = next
            files.append(contentsOf: next.files)
        } catch { self.error = error.localizedDescription }
    }

    private func preview(_ file: SharePage.File) async {
        guard let page, !busy else { return }
        busy = true
        defer { busy = false }
        error = nil
        do { selected = try await workspace.backend.read(file, from: page) }
        catch { self.error = error.localizedDescription }
    }

    private func save(_ file: SharedContent) {
        guard let data = file.data else { return }
        let panel = NSSavePanel()
        panel.nameFieldStringValue = URL(fileURLWithPath: file.path).lastPathComponent
        if panel.runModal() == .OK, let url = panel.url {
            do { try data.write(to: url, options: .atomic) }
            catch { self.error = error.localizedDescription }
        }
    }
}
