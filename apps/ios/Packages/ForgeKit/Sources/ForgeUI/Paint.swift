import ForgeText
import SwiftUI

/// The colors of apps/ios/DESIGN.md, by the role each has there. A test
/// reads that file's tables and holds these to them.
enum Paint: String, CaseIterable, ShapeStyle {
    case canvas, panel, raised, rule, edge, text, muted, accent
    case accentFill = "accent-fill"
    case onAccent = "on-accent"
    case good, bad
    case botSky = "bot-sky"
    case botViolet = "bot-violet"
    case botTeal = "bot-teal"
    case botRose = "bot-rose"
    case botLime = "bot-lime"
    case botOrchid = "bot-orchid"
    case markHeading = "mark-heading"
    case markCode = "mark-code"
    case markLink = "mark-link"
    case codeKeyword = "code-keyword"
    case codeName = "code-name"
    case codeString = "code-string"
    case codeNumber = "code-number"
    case stage
    case onStage = "on-stage"

    /// `0xRRGGBB` in the dark and in the light.
    var values: (dark: UInt32, light: UInt32) {
        switch self {
        case .canvas: (0x101114, 0xF6F6F8)
        case .panel: (0x1B1D22, 0xEAEBEF)
        case .raised: (0x2C3038, 0xDADCE2)
        case .rule: (0x24272D, 0xDADCE2)
        case .edge: (0x6A6F7B, 0x7E828C)
        case .text: (0xD9DBE0, 0x1B1D22)
        case .muted: (0x8E929B, 0x5A5E68)
        case .accent: (0xD9A55B, 0x85530E)
        case .accentFill: (0xD9A55B, 0xB8791F)
        case .onAccent: (0x101114, 0x1B1D22)
        case .good: (0x86C79A, 0x1B6E3F)
        case .bad: (0xE39187, 0xAD3527)
        case .botSky: (0x7FB4E0, 0x1B659F)
        case .botViolet: (0xB79BE8, 0x6646BC)
        case .botTeal: (0x6FC7C1, 0x15716A)
        case .botRose: (0xE59BC0, 0xA83671)
        case .botLime: (0xB5C86A, 0x566810)
        case .botOrchid: (0xD97FD9, 0x972F97)
        case .markHeading: (0xA4B4F4, 0x3A4CB4)
        case .markCode: (0x8CCBDA, 0x156476)
        case .markLink: (0x7FB4E0, 0x1B659F)
        case .codeKeyword: (0xBE9CEC, 0x7440BC)
        case .codeName: (0x8FB8F0, 0x215DA8)
        case .codeString: (0xC6CF92, 0x596412)
        case .codeNumber: (0xDFA8CC, 0xA13D79)
        case .stage: (0x000000, 0x000000)
        case .onStage: (0xF6F6F8, 0xF6F6F8)
        }
    }

    func resolve(in environment: EnvironmentValues) -> Color {
        let hex = environment.colorScheme == .dark ? values.dark : values.light
        let part = { (shift: UInt32) in Double(hex >> shift & 0xFF) / 255 }
        return Color(.sRGB, red: part(16), green: part(8), blue: part(0))
    }

    init(_ hue: Hue) {
        self =
            switch hue {
            case .sky: .botSky
            case .violet: .botViolet
            case .teal: .botTeal
            case .rose: .botRose
            case .lime: .botLime
            case .orchid: .botOrchid
            }
    }

    init(_ tone: Standing.Tone) {
        self =
            switch tone {
            case .accent: .accent
            case .good: .good
            case .muted: .muted
            case .bad: .bad
            }
    }
}
