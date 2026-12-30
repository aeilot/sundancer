import Foundation

// Prefer an explicit in-app choice, leaving macOS and the TUI's language alone.
enum AppLanguage: String, CaseIterable {
    case system, en, simplified = "zh-Hans", traditional = "zh-Hant", ja, ko, es

    var title: String {
        switch self {
        case .system: L("System")
        case .en: "English"
        case .simplified: "简体中文"
        case .traditional: "繁體中文"
        case .ja: "日本語"
        case .ko: "한국어"
        case .es: "Español"
        }
    }

    static var selected: AppLanguage {
        AppLanguage(rawValue: UserDefaults.standard.string(forKey: "language") ?? "") ?? .system
    }

    var locale: Locale {
        self == .system ? .autoupdatingCurrent : Locale(identifier: rawValue)
    }

    private static let bundles: [String: Bundle] = {
        var result: [String: Bundle] = [:]
        for language in AppLanguage.allCases where language != .system {
            if let path = Bundle.main.path(forResource: language.rawValue, ofType: "lproj") {
                result[language.rawValue] = Bundle(path: path)
            }
        }
        return result
    }()

    var bundle: Bundle { Self.bundles[rawValue] ?? .main }
}

func L(_ key: String, _ arguments: CVarArg...) -> String {
    let language = AppLanguage.selected
    let pattern = language.bundle.localizedString(forKey: key, value: key, table: nil)
    return arguments.isEmpty ? pattern : String(format: pattern, locale: language.locale, arguments: arguments)
}

enum Appearance: String, CaseIterable {
    case system, light, dark

    var title: String {
        switch self {
        case .system: L("System")
        case .light: L("Light")
        case .dark: L("Dark")
        }
    }
}
