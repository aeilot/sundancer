import SwiftUI

/// Small monochrome navigation marks. The stroke weight follows the active tab.
struct WorkspaceSymbol: View {
    let tab: WorkspaceTab
    let selected: Bool

    var body: some View {
        Canvas { context, size in
            context.scaleBy(x: size.width / 20, y: size.height / 18)
            var path = Path()
            switch tab {
            case .jobs:
                // A completed step followed by a waiting one.
                path.addLines([CGPoint(x: 1.5, y: 4.5), CGPoint(x: 3.6, y: 6.5), CGPoint(x: 7, y: 2.6)])
                path.addEllipse(in: CGRect(x: 1.8, y: 11, width: 4.5, height: 4.5))
                path.addLines([CGPoint(x: 10, y: 4.5), CGPoint(x: 18.5, y: 4.5)])
                path.addLines([CGPoint(x: 10, y: 13.25), CGPoint(x: 16, y: 13.25)])
            case .machines:
                // Two devices sharing a baseline.
                path.addRoundedRect(in: CGRect(x: 1, y: 2, width: 14, height: 10), cornerSize: CGSize(width: 1.8, height: 1.8))
                path.addLines([CGPoint(x: 7, y: 12), CGPoint(x: 7, y: 15.5)])
                path.addLines([CGPoint(x: 4, y: 15.5), CGPoint(x: 9, y: 15.5)])
                let front = Path(roundedRect: CGRect(x: 12, y: 6, width: 7, height: 10), cornerRadius: 1.2)
                context.stroke(path, with: .foreground, style: style)
                context.blendMode = .destinationOut
                context.fill(Path(CGRect(x: 9.5, y: 3.5, width: 10.5, height: 11)), with: .color(.white))
                context.blendMode = .normal
                path = front
                path.addLines([CGPoint(x: 15, y: 13.5), CGPoint(x: 16, y: 13.5)])
            case .sessions:
                // A message with a terminal prompt inside.
                path.move(to: CGPoint(x: 7.4, y: 13.5))
                path.addLine(to: CGPoint(x: 4, y: 16.3))
                path.addLine(to: CGPoint(x: 4, y: 13.5))
                path.addQuadCurve(to: CGPoint(x: 1.4, y: 10.5), control: CGPoint(x: 1.4, y: 13.5))
                path.addLine(to: CGPoint(x: 1.4, y: 5.4))
                path.addQuadCurve(to: CGPoint(x: 4.6, y: 2.1), control: CGPoint(x: 1.4, y: 2.1))
                path.addLine(to: CGPoint(x: 15.4, y: 2.1))
                path.addQuadCurve(to: CGPoint(x: 18.6, y: 5.4), control: CGPoint(x: 18.6, y: 2.1))
                path.addLine(to: CGPoint(x: 18.6, y: 10.3))
                path.addQuadCurve(to: CGPoint(x: 15.4, y: 13.5), control: CGPoint(x: 18.6, y: 13.5))
                path.closeSubpath()
                path.addLines([CGPoint(x: 5.8, y: 5.7), CGPoint(x: 8, y: 7.8), CGPoint(x: 5.8, y: 9.9)])
                path.addLines([CGPoint(x: 10.6, y: 9.9), CGPoint(x: 14, y: 9.9)])
            }
            context.stroke(path, with: .foreground, style: style)
        }
        .frame(width: 17, height: 16)
        .accessibilityHidden(true)
    }

    private var style: StrokeStyle {
        StrokeStyle(lineWidth: selected ? 1.95 : 1.7, lineCap: .round, lineJoin: .round)
    }
}
