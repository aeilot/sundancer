import Foundation
import IOKit

/// An appearance preference for a full device ID, independent of its nickname,
/// operating system, online state and authorization.
enum DeviceIcon: String, CaseIterable, Identifiable, Sendable {
    case processor, laptop, display, mini
    case tower, workstation, rack, storage
    case gpu, board, tablet, cloud

    var id: Self { self }
    var title: String {
        switch self {
        case .processor: L("Processor")
        case .laptop: L("Laptop")
        case .display: L("Desktop")
        case .mini: L("Mini PC")
        case .tower: L("Tower")
        case .workstation: L("Workstation")
        case .rack: L("Rack server")
        case .storage: L("Network storage")
        case .gpu: L("Graphics card")
        case .board: L("Single-board computer")
        case .tablet: L("Tablet")
        case .cloud: L("Cloud")
        }
    }

    /// At small menu sizes use the corresponding system silhouette.
    var symbol: String {
        switch self {
        case .processor: "cpu"
        case .laptop: "laptopcomputer"
        case .display: "desktopcomputer"
        case .mini: "macmini"
        case .tower: "macpro.gen3"
        case .workstation: "macstudio"
        case .rack: "server.rack"
        case .storage: "externaldrive.connected.to.line.below"
        case .gpu: "fan"
        case .board: "memorychip"
        case .tablet: "ipad"
        case .cloud: "cloud"
        }
    }

    private static let thisMac: DeviceIcon = {
        let battery = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("AppleSmartBattery"))
        guard battery != IO_OBJECT_NULL else { return .processor }
        IOObjectRelease(battery)
        return .laptop
    }()

    static func suggested(for device: Machine) -> DeviceIcon {
        device.local ? thisMac : .processor
    }
}
