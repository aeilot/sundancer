import SwiftUI

struct DeviceIconPicker: View {
    let desktop: Desktop
    let machine: Machine
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var hover: DeviceIcon?
    @State private var highlight: DeviceIcon?
    @FocusState private var navigating: Bool
    private var current: DeviceIcon { desktop.icon(for: machine) }
    private let columns = 4

    var body: some View {
        VStack(spacing: 8) {
            HStack {
                Text(machine.name).font(.headline).lineLimit(1)
                Spacer()
                Button(L("Default")) {
                    desktop.setIcon(nil, for: machine)
                    dismiss()
                }
                .disabled(!desktop.hasCustomIcon(for: machine))
                .controlSize(.small)
            }
            .padding(.horizontal, 4)
            LazyVGrid(columns: Array(repeating: GridItem(.fixed(73), spacing: 5), count: columns), spacing: 5) {
                ForEach(DeviceIcon.allCases) { icon in
                    choice(icon)
                }
            }
            .focusable()
            .focusEffectDisabled()
            .focused($navigating)
            .onAppear { navigating = true }
            .onKeyPress(keys: [.upArrow, .downArrow, .leftArrow, .rightArrow], phases: [.down, .repeat]) { key in
                let items = DeviceIcon.allCases
                let index = items.firstIndex(of: highlight ?? current) ?? 0
                let offset: Int = switch key.key {
                case .upArrow: -columns
                case .downArrow: columns
                case .leftArrow: -1
                default: 1
                }
                hover = nil
                highlight = items[(index + offset + items.count) % items.count]
                return .handled
            }
            .onKeyPress(keys: [.return, .space]) { _ in
                select(highlight ?? current)
                return .handled
            }
            Text((hover ?? highlight ?? current).title)
                .font(.callout).foregroundStyle(.secondary).lineLimit(1)
                .accessibilityHidden(true)
        }
        .padding(13).frame(width: 337)
    }

    private func choice(_ icon: DeviceIcon) -> some View {
        let selected = icon == current
        let active = icon == (hover ?? highlight)
        return Button { select(icon) } label: {
            HardwarePortrait(icon: icon)
                .frame(width: 61, height: 46)
                .scaleEffect(active && !reduceMotion ? 1.055 : 1)
                .frame(width: 73, height: 61)
                .background {
                    let tile = RoundedRectangle(cornerRadius: 10, style: .continuous)
                    tile.fill(selected ? Color.sun.opacity(0.12) : Color.primary.opacity(active ? 0.085 : 0))
                    if selected || active {
                        tile.strokeBorder(selected ? Color.sun : Color.secondary, lineWidth: selected ? 1.75 : 1.2)
                    }
                }
                .overlay(alignment: .bottomTrailing) {
                    if selected {
                        Image(systemName: "checkmark.circle.fill")
                            .symbolRenderingMode(.palette).foregroundStyle(Color.canvas, Color.sun)
                            .font(.system(size: 13, weight: .semibold)).padding(3)
                    }
                }
                .contentShape(Rectangle())
                .animation(reduceMotion ? nil : WorkspaceMotion.feedback, value: active)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(icon.title)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .onHover { isOver in
            if isOver { hover = icon; highlight = nil }
            else if hover == icon { hover = nil }
        }
    }

    private func select(_ icon: DeviceIcon) {
        desktop.setIcon(icon, for: machine)
        dismiss()
    }
}
