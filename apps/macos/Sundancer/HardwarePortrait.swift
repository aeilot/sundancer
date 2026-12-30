import SwiftUI

struct HardwarePortrait: View {
    let icon: DeviceIcon
    var online: Bool? = nil
    @Environment(\.colorScheme) private var scheme
    @Environment(\.colorSchemeContrast) private var colorContrast

    var body: some View {
        Canvas { context, size in
            let scale = min(size.width / 120, size.height / 88)
            context.translateBy(x: (size.width - 120 * scale) / 2, y: (size.height - 88 * scale) / 2)
            context.scaleBy(x: scale, y: scale)
            switch icon {
            case .processor: Self.processor(&context)
            case .laptop, .display: Self.mac(&context, portable: icon == .laptop)
            case .tower: Self.worker(&context, connected: online == true, dark: scheme == .dark)
            case .mini, .workstation: Self.compact(&context, tall: icon == .workstation)
            case .rack: Self.rack(&context)
            case .storage: Self.storage(&context)
            case .gpu: Self.graphics(&context)
            case .board: Self.board(&context)
            case .tablet: Self.tablet(&context)
            case .cloud: Self.cloud(&context)
            }
        }
        .shadow(color: .black.opacity(colorContrast == .increased ? 0 : 0.14), radius: 2, y: 2)
        .accessibilityHidden(true)
    }

    private static let amber = Color(red: 1, green: 0.58, blue: 0.25)
    private static func point(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x, y: y) }
    private static func circle(_ x: CGFloat, _ y: CGFloat, _ radius: CGFloat) -> Path {
        Path(ellipseIn: CGRect(x: x - radius, y: y - radius, width: 2 * radius, height: 2 * radius))
    }
    private static func gray(_ level: Double) -> Color { Color(white: level) }
    private static func rect(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ radius: CGFloat) -> Path {
        Path(roundedRect: CGRect(x: x, y: y, width: w, height: h), cornerRadius: radius)
    }
    private static func polygon(_ points: [CGPoint]) -> Path {
        Path { path in
            path.addLines(points)
            path.closeSubpath()
        }
    }
    private static func metal(_ values: [Double], _ x: CGFloat, _ end: CGFloat) -> GraphicsContext.Shading {
        .linearGradient(Gradient(colors: values.map(gray)), startPoint: CGPoint(x: x, y: 0), endPoint: CGPoint(x: end, y: 0))
    }

    private static func mac(_ context: inout GraphicsContext, portable: Bool) {
        let edge: CGFloat = portable ? 14 : 11
        let w = 120 - 2 * edge
        let y: CGFloat = portable ? 13 : 6
        if !portable {
            context.fill(rect(53, 63, 14, 15, 1), with: metal([0.68, 0.8, 0.64], 53, 67))
            context.fill(rect(41, 77, 38, 2.7, 1.3), with: metal([0.62, 0.91, 0.74], 41, 79))
        }
        let shell = rect(edge, y, w, 61, 5)
        context.fill(shell, with: .color(gray(0.045)))
        context.stroke(shell, with: metal([0.62, 0.86, 0.69], edge, 120 - edge), lineWidth: 1)
        let screen = rect(edge + 2.3, y + 2.1, w - 4.6, 56, 3.2)
        context.drawLayer { display in
            display.clip(to: screen)
            let sun = CGPoint(x: 60, y: y + 40)
            display.fill(screen, with: .radialGradient(Gradient(stops: [
                .init(color: Color(red: 1, green: 0.93, blue: 0.70), location: 0),
                .init(color: Color(red: 1, green: 0.56, blue: 0.15), location: 0.17),
                .init(color: Color(red: 0.72, green: 0.22, blue: 0.10), location: 0.33),
                .init(color: Color(red: 0.13, green: 0.10, blue: 0.16), location: 0.76),
                .init(color: Color(red: 0.06, green: 0.07, blue: 0.11), location: 1)
            ]), center: sun, startRadius: 1, endRadius: 46))
            display.fill(Path(ellipseIn: CGRect(x: 49, y: y + 29, width: 22, height: 22)),
                         with: .color(Color(red: 1, green: 0.94, blue: 0.76)))
            let horizon = Path {
                $0.move(to: CGPoint(x: 0, y: y + 54))
                $0.addQuadCurve(to: CGPoint(x: 120, y: y + 54), control: CGPoint(x: 60, y: y + 20))
                $0.addLine(to: CGPoint(x: 120, y: y + 62))
                $0.addLine(to: CGPoint(x: 0, y: y + 62))
                $0.closeSubpath()
            }
            display.fill(horizon, with: .color(Color(red: 0.035, green: 0.045, blue: 0.076)))
            display.stroke(horizon, with: .color(.orange.opacity(0.85)), lineWidth: 0.8)
        }
        if portable {
            context.fill(rect(55, y + 1, 10, 3.3, 1), with: .color(gray(0.04)))
            context.fill(rect(4, 73, 112, 4, 1.8), with: metal([0.58, 0.91, 0.79, 0.92, 0.62], 4, 116))
            context.fill(rect(52, 73, 16, 1.7, 0.8), with: .color(gray(0.48)))
            context.fill(rect(9, 76.8, 102, 0.9, 0.45), with: .color(gray(0.34)))
        }
    }

    private static func worker(_ context: inout GraphicsContext, connected: Bool, dark: Bool) {
        let side = polygon([CGPoint(x: 32, y: 13), CGPoint(x: 51, y: 6), CGPoint(x: 51, y: 72), CGPoint(x: 32, y: 78)])
        let top = polygon([CGPoint(x: 32, y: 13), CGPoint(x: 51, y: 6), CGPoint(x: 89, y: 6), CGPoint(x: 70, y: 13)])
        context.fill(side, with: metal([0.33, 0.14], 32, 51))
        context.fill(top, with: .color(gray(0.67)))
        let panel = polygon([CGPoint(x: 70, y: 13), CGPoint(x: 89, y: 6), CGPoint(x: 89, y: 70), CGPoint(x: 70, y: 78)])
        context.fill(panel, with: metal([0.25, 0.36, 0.23], 70, 89))
        context.stroke(panel, with: .color(gray(dark ? 0.6 : 0.22)), lineWidth: 0.5)
        context.fill(rect(32, 13, 38, 65, 2), with: metal([0.45, 0.4, 0.33], 32, 70))
        context.stroke(rect(32, 13, 38, 65, 2), with: .color(gray(0.7)), lineWidth: 0.65)
        context.fill(rect(35, 24, 32, 50, 1.5), with: .color(gray(0.13)))
        for index in 0..<11 {
            let x: CGFloat = 36 + CGFloat(index) * 2.86
            context.fill(rect(x, 25, 1.45, 48, 0.65), with: .color(gray(0.33)))
        }
        context.fill(rect(37, 18, 7, 1.5, 0.6), with: .color(gray(0.1)))
        context.fill(rect(46, 18, 4, 1.5, 0.6), with: .color(gray(0.1)))
        context.fill(Path(ellipseIn: CGRect(x: 60, y: 16.3, width: 4.7, height: 4.7)), with: .color(gray(0.13)))
        context.fill(Path(ellipseIn: CGRect(x: 61.2, y: 17.5, width: 2.3, height: 2.3)),
                     with: .color(connected ? .green : gray(0.4)))
        for x in [35, 60] { context.fill(rect(CGFloat(x), 78, 7, 2, 0.5), with: .color(gray(0.22))) }
    }

    /// The neutral icon is a compute die, not a guess about the chassis.
    private static func processor(_ c: inout GraphicsContext) {
        let pin = metal([0.58, 0.93, 0.7], 22, 98)
        for n in 0..<9 {
            let p = CGFloat(n) * 6.5
            for y: CGFloat in [6, 74] { c.fill(rect(32.5 + p, y, 3, 8, 1.2), with: pin) }
            for x: CGFloat in [22, 90] { c.fill(rect(x, 16.5 + p, 8, 3, 1.2), with: pin) }
        }
        c.fill(rect(28, 12, 64, 64, 8), with: metal([0.34, 0.15, 0.32, 0.12], 28, 92))
        c.stroke(rect(28, 12, 64, 64, 8), with: .color(gray(0.71)), lineWidth: 0.9)
        let cap = rect(33, 17, 54, 54, 5)
        c.fill(cap, with: .linearGradient(Gradient(colors: [gray(0.93), gray(0.63), gray(0.82), gray(0.51)]),
                                          startPoint: point(33, 17), endPoint: point(85, 74)))
        c.stroke(cap, with: .color(.white.opacity(0.85)), lineWidth: 0.7)
        c.fill(circle(38, 22, 1.6), with: .color(gray(0.34)))
        c.fill(rect(42, 26, 36, 36, 5), with: metal([0.21, 0.10], 42, 78))
        c.stroke(rect(42, 26, 36, 36, 5), with: .color(gray(0.43)), lineWidth: 0.9)
        horizon(&c, center: point(60, 47), scale: 1)
    }

    private static func horizon(_ c: inout GraphicsContext, center: CGPoint, scale: CGFloat) {
        c.drawLayer { layer in
            layer.translateBy(x: center.x, y: center.y)
            layer.scaleBy(x: scale, y: scale)
            let sun = Path {
                $0.addArc(center: .zero, radius: 8, startAngle: .degrees(180), endAngle: .zero, clockwise: false)
            }
            layer.fill(sun, with: .linearGradient(Gradient(colors: [.yellow, amber]),
                                                   startPoint: point(0, -8), endPoint: .zero))
            layer.fill(rect(-12, 1.5, 24, 1.8, 0.9), with: .color(amber))
            layer.fill(rect(-6, 5.2, 12, 1.4, 0.7), with: .color(amber.opacity(0.65)))
        }
    }

    private static func compact(_ c: inout GraphicsContext, tall: Bool) {
        let y: CGFloat = tall ? 35 : 45
        let bottom: CGFloat = tall ? 72 : 64
        let top = y - 24
        let height = bottom - y
        let face = metal([0.48, 0.74, 0.69, 0.67, 0.79, 0.52], 12, 108)
        c.fill(rect(21, bottom - 1, 78, 4, 2), with: .color(gray(0.15)))
        c.fill(rect(12, top + 8, 96, bottom - top - 8, 9), with: face)
        c.fill(rect(12, top, 96, 30, 10), with: .linearGradient(
            Gradient(colors: [gray(0.71), gray(0.92)]), startPoint: point(44, top), endPoint: point(62, y + 6)))
        c.stroke(rect(12, top, 96, 30, 10), with: .color(gray(0.96)), lineWidth: 0.75)
        let center = tall ? y + height * 0.55 : y + 12
        for x in [26, 36] { c.fill(rect(CGFloat(x), center - 1.5, 6, 2.9, 1.4), with: .color(gray(0.17))) }
        if tall {
            c.fill(rect(69, center - 0.8, 14, 1.6, 0.65), with: .color(gray(0.14)))
            for n in 0..<17 { c.fill(rect(28 + CGFloat(n)*4, bottom - 2, 2, 2, 1), with: .color(gray(0.31))) }
        } else {
            c.fill(circle(85, center, 2.5), with: .color(gray(0.16)))
        }
        c.fill(circle(93, center, 1.2), with: .color(.white))
        c.drawLayer { layer in
            layer.translateBy(x: 60, y: top + 15)
            layer.scaleBy(x: 1, y: 0.54)
            layer.fill(circle(0, 0, 10.5), with: .color(gray(0.44)))
            horizon(&layer, center: point(0, 1), scale: 0.66)
        }
    }

    private static func rack(_ c: inout GraphicsContext) {
        c.fill(polygon([point(9, 24), point(24, 12), point(96, 12), point(111, 24)]),
               with: metal([0.56, 0.79, 0.48], 9, 111))
        for n in 0..<3 {
            let y = 23 + CGFloat(n) * 18
            let slot = rect(8, y, 104, 17, 2.3)
            c.fill(slot, with: metal([0.42, 0.29, 0.40], 8, 112))
            c.stroke(slot, with: .color(gray(0.72)), lineWidth: 0.65)
            c.fill(rect(15, y + 2, 90, 13, 1.5), with: .color(gray(0.10)))
            for x: CGFloat in [11.5, 108.5] {
                for offset: CGFloat in [5, 12] { c.fill(circle(x, y + offset, 1.3), with: .color(gray(0.16))) }
            }
            for k in 0..<4 {
                let x = 18 + CGFloat(k) * 17
                c.fill(rect(x, y + 4, 15, 9, 1.2), with: metal([0.35, 0.24], x, x + 15))
                c.fill(rect(x + 2, y + 6, 11, 2, 0.7), with: .color(gray(0.15)))
                c.fill(rect(x + 2, y + 10, 5, 1.3, 0.65), with: .color(gray(0.58)))
            }
            c.fill(circle(98, y + 8.5, 1.8), with: .color(amber))
            c.fill(circle(92, y + 8.5, 1.4), with: .color(gray(0.86)))
        }
    }

    private static func storage(_ c: inout GraphicsContext) {
        let panel = rect(20, 21, 80, 54, 5)
        c.fill(polygon([point(20, 25), point(30, 12), point(90, 12), point(100, 25)]),
               with: metal([0.67, 0.8, 0.63], 20, 100))
        c.fill(panel, with: metal([0.30, 0.2, 0.29], 20, 100))
        c.stroke(panel, with: .color(gray(0.66)), lineWidth: 0.85)
        for j in 0..<4 {
            let x = 24 + CGFloat(j) * 15
            c.fill(rect(x, 25, 13, 46, 2), with: .color(gray(0.08)))
            c.fill(rect(x + 1, 26, 11, 40, 1.5), with: metal([0.42, 0.31, 0.44], x, x + 13))
            c.fill(rect(x + 3, 28, 7, 14, 1), with: .color(gray(0.18)))
            c.fill(rect(x + 4, 60, 5, 1.6, 0.8), with: .color(gray(0.8)))
        }
        for n in 0..<4 { c.fill(circle(91, 30 + CGFloat(n) * 5, 1.25), with: .color(amber)) }
        c.fill(circle(91, 64, 3.7), with: .color(gray(0.12)))
        c.stroke(circle(91, 64, 3.7), with: .color(gray(0.57)), lineWidth: 0.9)
        for x: CGFloat in [25, 84] { c.fill(rect(x, 75, 11, 2.5, 0.8), with: .color(gray(0.16))) }
    }

    private static func graphics(_ c: inout GraphicsContext) {
        c.fill(rect(8, 15, 3.7, 60, 1), with: .color(gray(0.74)))
        c.fill(rect(4, 14, 8, 2, 1), with: .color(gray(0.86)))
        c.fill(rect(20, 62, 60, 7, 1.5), with: .color(gray(0.19)))
        for n in 0..<23 {
            c.fill(rect(22 + CGFloat(n)*2.4, 65, 1.8, 4, 0.3), with: .color(amber))
        }
        let plate = polygon([point(12, 19),point(104, 19),point(112, 27),point(112, 58),point(106, 64),point(12, 64)])
        c.fill(plate, with: metal([0.36, 0.29, 0.56, 0.24], 12, 112))
        c.stroke(plate, with: .color(gray(0.74)), lineWidth: 1)
        for x: CGFloat in [37, 86] {
            c.drawLayer { fan in
                fan.translateBy(x: x, y: 41.5)
                fan.fill(circle(0, 0, 20.2), with: .color(gray(0.09)))
                fan.stroke(circle(0, 0, 20.2), with: .color(gray(0.51)), lineWidth: 1)
                for _ in 0..<11 {
                    let blade = Path {
                        $0.move(to: point(0, -4))
                        $0.addQuadCurve(to: point(1, -18), control: point(-6, -10))
                        $0.addQuadCurve(to: point(9, -16), control: point(7, -18))
                        $0.addQuadCurve(to: point(2, -4), control: point(1, -13))
                        $0.closeSubpath()
                    }
                    fan.fill(blade, with: metal([0.23, 0.53], -3, 9))
                    fan.rotate(by: .degrees(360.0 / 11))
                }
                fan.fill(circle(0, 0, 6.5), with: metal([0.45, 0.19], -6, 6))
                fan.stroke(circle(0, 0, 6.5), with: .color(amber), lineWidth: 0.75)
            }
        }
    }

    private static func board(_ c: inout GraphicsContext) {
        let substrate = rect(14, 13, 91, 62, 6)
        c.fill(substrate, with: .linearGradient(Gradient(colors: [
            Color(red: 0.14, green: 0.52, blue: 0.39), Color(red: 0.03, green: 0.27, blue: 0.23)
        ]), startPoint: point(16, 14), endPoint: point(80, 70)))
        c.stroke(substrate, with: .color(.mint.opacity(0.56)), lineWidth: 1)
        for x: CGFloat in [20, 98] {
            for y: CGFloat in [19, 69] {
                c.fill(circle(x, y, 3.1), with: .color(amber))
                c.fill(circle(x, y, 1.8), with: .color(gray(0.18)))
            }
        }
        c.fill(rect(26, 16, 57, 8, 1.2), with: .color(gray(0.13)))
        for n in 0..<16 {
            let x = 29 + CGFloat(n) * 3.4
            for y: CGFloat in [18.5, 21.5] { c.fill(circle(x, y, 0.85), with: .color(amber)) }
        }
        for y: CGFloat in [24, 38, 52] {
            c.fill(rect(88, y, 20, 12, 1.25), with: metal([0.61, 0.91, 0.59], 88, 108))
            c.fill(rect(104, y + 2, 1.4, 8, 0.7), with: .color(gray(0.38)))
        }
        for x: CGFloat in [29, 58] {
            c.fill(rect(x, 65, 17, 12, 1.75), with: metal([0.47, 0.89, 0.62], x, x + 17))
        }
        c.fill(rect(17, 31, 18, 21, 1.5), with: .color(gray(0.21)))
        c.fill(rect(70, 35, 12, 20, 1.5), with: .color(gray(0.14)))
        c.fill(rect(39, 30, 27, 27, 2.4), with: metal([0.22, 0.14], 39, 66))
        horizon(&c, center: point(52.5, 46), scale: 0.8)
        for n in 0..<6 {
            let x = 42 + CGFloat(n) * 4.3
            for y: CGFloat in [27, 57] { c.fill(rect(x, y, 1.5, 3, 0.4), with: .color(gray(0.82))) }
        }
    }

    private static func tablet(_ c: inout GraphicsContext) {
        c.fill(rect(32, 5, 56, 78, 6), with: .color(gray(0.08)))
        c.stroke(rect(32, 5, 56, 78, 6), with: metal([0.57, 0.97, 0.63], 32, 88), lineWidth: 1.2)
        c.drawLayer { screen in
            let pane = rect(35, 8, 50, 72, 4)
            screen.clip(to: pane)
            screen.fill(pane, with: .linearGradient(Gradient(colors: [
                Color(red: 0.09, green: 0.08, blue: 0.21), Color(red: 0.78, green: 0.28, blue: 0.14), amber
            ]), startPoint: point(60, 10), endPoint: point(60, 54)))
            screen.fill(circle(60, 53, 12), with: .color(Color(red: 1, green: 0.94, blue: 0.75)))
            screen.fill(circle(60, 153, 102), with: .color(Color(red: 0.08, green: 0.07, blue: 0.13)))
            screen.fill(rect(52, 77, 16, 0.9, 0.45), with: .color(.white))
        }
        c.fill(rect(91, 15, 3.4, 52, 1.7), with: metal([0.84, 1, 0.67], 91, 94))
        c.fill(polygon([point(91, 67), point(92.7, 72), point(94.4, 67)]), with: .color(gray(0.83)))
    }

    private static func cloud(_ c: inout GraphicsContext) {
        let cloud = Path { p in
            p.move(to: point(32, 71))
            p.addCurve(to: point(29, 31), control1: point(5, 71), control2: point(4, 36))
            p.addCurve(to: point(86, 32), control1: point(37, 1), control2: point(80, 2))
            p.addCurve(to: point(87, 71), control1: point(115, 32), control2: point(117, 71))
            p.closeSubpath()
        }
        c.fill(cloud, with: .linearGradient(Gradient(colors: [
            Color(red: 0.95, green: 0.97, blue: 1), Color(red: 0.70, green: 0.82, blue: 0.97),
            Color(red: 0.42, green: 0.57, blue: 0.77)
        ]), startPoint: point(55, 12), endPoint: point(70, 75)))
        c.stroke(cloud, with: .color(Color(red: 0.56, green: 0.71, blue: 0.9)), lineWidth: 1)
        for y: CGFloat in [37, 49] {
            c.fill(rect(40, y, 40, 10, 3), with: .color(Color(red: 0.21, green: 0.33, blue: 0.49)))
            c.fill(circle(73, y + 5, 1.9), with: .color(amber))
            c.fill(rect(45, y + 4, 16, 2, 1), with: .color(.white.opacity(0.72)))
        }
    }
}
