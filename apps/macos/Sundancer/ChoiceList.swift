import SwiftUI

/// A short, keyboard-navigable list for the prompt controls. Long identifiers
/// keep both ends visible. Help and VoiceOver still get the entire label.
struct Choice {
    let title: String
    let symbol: String
    let detail: String?
    let selected: Bool
    let enabled: Bool
    let separated: Bool
    let opensList: Bool
    let action: () -> Void

    init(_ title: String, _ symbol: String, detail: String? = nil,
         selected: Bool = false, enabled: Bool = true, separated: Bool = false,
         opensList: Bool = false, action: @escaping () -> Void) {
        self.title = title
        self.symbol = symbol
        self.detail = detail
        self.selected = selected
        self.enabled = enabled
        self.separated = separated
        self.opensList = opensList
        self.action = action
    }
}

struct ChoiceList: View {
    let choices: [Choice]
    var width: CGFloat = 230
    var back: (() -> Void)?
    @State private var highlight: Int?
    @FocusState private var focused: Bool

    private var height: CGFloat {
        min(289, CGFloat(choices.count) * 33 + CGFloat(choices.filter(\.separated).count) * 11)
    }

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(choices.indices, id: \.self) { index in
                        let item = choices[index]
                        if item.separated { Divider().padding(.vertical, 5).padding(.horizontal, 6) }
                        row(item, at: index).id(index)
                    }
                }
            }
            .frame(height: height)
            .scrollBounceBehavior(.basedOnSize)
            .padding(7)
            .frame(width: width)
            .focusable()
            .focusEffectDisabled()
            .focused($focused)
            .onAppear {
                focused = true
                if let selected = choices.firstIndex(where: \.selected) {
                    proxy.scrollTo(selected, anchor: .center)
                }
            }
            .onKeyPress(keys: [.upArrow, .downArrow], phases: [.down, .repeat]) { key in
                let rows = choices.indices.filter { choices[$0].enabled }
                guard !rows.isEmpty else { return .ignored }
                let forward = key.key == .downArrow
                let current = highlight ?? choices.firstIndex(where: \.selected)
                let offset = current.flatMap { rows.firstIndex(of: $0) } ?? (forward ? -1 : 0)
                let next = rows[(offset + (forward ? 1 : -1) + rows.count) % rows.count]
                highlight = next
                proxy.scrollTo(next)
                return .handled
            }
            .onKeyPress(.leftArrow) {
                guard let back else { return .ignored }
                back()
                return .handled
            }
            .onKeyPress(keys: [.return, .space, .rightArrow]) { key in
                guard let highlight, choices.indices.contains(highlight) else { return .ignored }
                let choice = choices[highlight]
                guard choice.enabled && (key.key != .rightArrow || choice.opensList) else { return .ignored }
                choice.action()
                return .handled
            }
        }
    }

    private func row(_ item: Choice, at index: Int) -> some View {
        Button(action: item.action) {
            HStack(spacing: 9) {
                Image(systemName: item.symbol)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(item.selected ? Color.sun : .secondary)
                    .frame(width: 17).accessibilityHidden(true)
                Text(item.title).fontWeight(item.selected ? .medium : .regular).truncationMode(.middle)
                Spacer(minLength: 2)
                if let detail = item.detail {
                    Text(detail).font(.callout).foregroundStyle(.secondary)
                        .truncationMode(.middle).frame(maxWidth: 92, alignment: .trailing)
                }
                if item.selected {
                    Image(systemName: "checkmark").font(.system(size: 12, weight: .bold)).foregroundStyle(Color.sun)
                } else if item.opensList {
                    Image(systemName: "chevron.right").font(.system(size: 10, weight: .medium)).foregroundStyle(.tertiary)
                }
            }
            .lineLimit(1)
            .font(.system(size: 13))
            .padding(.horizontal, 9)
            .frame(height: 33)
            .background {
                RoundedRectangle(cornerRadius: 8)
                    .fill(item.selected ? Color.sun.opacity(highlight == index ? 0.19 : 0.105)
                          : Color.primary.opacity(highlight == index ? 0.07 : 0))
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!item.enabled)
        .focusable(false)
        .accessibilityAddTraits(item.selected ? .isSelected : [])
        .help(item.title)
        .onHover { over in
            if over && item.enabled { highlight = index }
            else if highlight == index { highlight = nil }
        }
    }
}

struct PromptControl: ButtonStyle {
    var active = false
    var accent = false

    func makeBody(configuration: Configuration) -> some View {
        StyledLabel(configuration: configuration, active: active, accent: accent)
    }

    private struct StyledLabel: View {
        let configuration: Configuration
        let active: Bool
        let accent: Bool
        @State private var hover = false

        var body: some View {
            configuration.label
                .lineLimit(1)
                .padding(.horizontal, 7)
                .frame(height: 27)
                .contentShape(Rectangle())
                .background {
                    let lit = hover || active || configuration.isPressed
                    RoundedRectangle(cornerRadius: 8)
                        .fill(accent ? Color.sun.opacity(lit ? 0.17 : 0.095) : Color.primary.opacity(lit ? 0.07 : 0))
                }
                .onHover { inside in withAnimation(WorkspaceMotion.feedback) { hover = inside } }
        }
    }
}
