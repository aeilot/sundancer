import SwiftUI

struct SessionsPage: View {
    let workspace: Workspace

    private var conversations: [Conversation] {
        let term = workspace.desktop.search.trimmingCharacters(in: .whitespacesAndNewlines)
        return workspace.conversations.filter { thread in
            term.isEmpty || thread.machine.name.localizedCaseInsensitiveContains(term)
                || thread.messages.contains { $0.text.localizedCaseInsensitiveContains(term) }
        }
    }

    var body: some View {
        if let thread = workspace.currentThread {
            conversation(thread)
        } else if workspace.conversations.isEmpty {
            VStack(spacing: 8) {
                Text(L("No sessions yet")).font(.system(size: 16, weight: .medium))
                Text(L("Discuss a task or continue from a result.")).foregroundStyle(.secondary)
            }.frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if conversations.isEmpty {
            ContentUnavailableView(L("No matching sessions"), systemImage: "magnifyingglass")
        } else {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(conversations) { thread in
                        Button {
                            workspace.desktop.showSearch = false
                            workspace.desktop.search = ""
                            workspace.conversationID = thread.id
                            workspace.focusToken += 1
                        } label: {
                            HStack(spacing: 14) {
                                HardwarePortrait(icon: workspace.desktop.icon(for: thread.machine))
                                    .frame(width: 46, height: 34)
                                VStack(alignment: .leading, spacing: 5) {
                                    Text(thread.title).font(.system(size: 14, weight: .medium)).lineLimit(1)
                                    HStack(spacing: 6) {
                                        Text(thread.machine.name)
                                        Text("·")
                                        Text(thread.agent.title)
                                        if let recent = thread.messages.last, thread.messages.count > 1 {
                                            Text("·")
                                            Text(recent.text).lineLimit(1)
                                        }
                                    }.font(.callout).foregroundStyle(.secondary)
                                }
                                Spacer()
                                Image(systemName: "chevron.right").font(.caption).foregroundStyle(.tertiary)
                            }
                            .padding(.vertical, 14)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        Divider().padding(.leading, 60)
                    }
                }
                .pageWidth(vertical: 18)
            }
        }
    }

    private func opening(for thread: Conversation) -> DeviceRoute? {
        if let reply = thread.messages.first(where: { $0.role != "user" }),
           let id = reply.taskID, let job = workspace.jobs.first(where: { $0.id == id }) {
            return DeviceRoute(workspace: workspace, job: job)
        }
        if thread.messages.isEmpty, let draft = workspace.draft, draft.threadID == thread.id {
            return DeviceRoute(workspace: workspace, draft: draft)
        }
        return nil
    }

    private func conversation(_ thread: Conversation) -> some View {
        ScrollViewReader { scroll in
            ConversationScroll(opening: opening(for: thread)) {
                LazyVStack(alignment: .leading, spacing: 20) {
                    ForEach(Array(thread.messages.enumerated()), id: \.offset) { _, message in
                        bubble(message)
                    }
                    if let draft = workspace.draft, draft.threadID == thread.id {
                        DraftCard(workspace: workspace, draft: draft)
                    }
                }
                .pageWidth()
            }
            .onChange(of: thread.messages.count) { scroll.scrollTo("latest", anchor: .bottom) }
            .onChange(of: workspace.draft?.loading) { scroll.scrollTo("latest", anchor: .bottom) }
        }
    }

    @ViewBuilder private func bubble(_ message: Message) -> some View {
        if message.role == "user" {
            PromptBubble(text: message.text, quotedTask: message.quotedTask)
        } else if let taskID = message.taskID, let job = workspace.jobs.first(where: { $0.id == taskID }) {
            JobCard(workspace: workspace, job: job, previewOutput: true, inSession: true)
                .id(taskID)
        } else {
            VStack(alignment: .leading, spacing: 7) {
                if message.role == "result" {
                    Label(L("Task result"), systemImage: "terminal").foregroundStyle(.secondary).font(.callout)
                    Text(message.text).codeBlock()
                } else {
                    Text(message.text).replyStyle()
                }
            }
        }
    }
}
