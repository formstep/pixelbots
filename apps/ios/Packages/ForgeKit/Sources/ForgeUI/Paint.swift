import ForgeText
import SwiftUI

/// The colors of apps/ios/DESIGN.md, by the role each has there. A test
/// reads that file's tables and holds these to them.
enum Paint: String, CaseIterable, ShapeStyle {
    case canvas, panel, raised, field
    case fieldEdge = "field-edge"
    case edge, text, muted
    case promptHint = "prompt-hint"
    case accentFill = "accent-fill"
    case onAccent = "on-accent"
    /// Over the Mac app's sidebar.
    case shade
    case attention, good, bad
    case badSoft = "bad-soft"
    case botSky = "bot-sky"
    case botViolet = "bot-violet"
    case botTeal = "bot-teal"
    case botRose = "bot-rose"
    case botLime = "bot-lime"
    case botOrchid = "bot-orchid"
    case botIndigo = "bot-indigo"
    case botIce = "bot-ice"
    case botStraw = "bot-straw"
    case botPlum = "bot-plum"
    case botMoss = "bot-moss"
    case botLilac = "bot-lilac"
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
        case .canvas: (0x191919, 0xFFFFFF)
        case .panel: (0x242424, 0xF0F2F5)
        case .raised: (0x2F2F2F, 0xE2E5EA)
        case .field: (0x1D1D1D, 0xFFFFFF)
        case .fieldEdge: (0xFFFFFF, 0x000000)
        case .edge: (0x7C7C7C, 0x747982)
        case .text: (0xF0F0F0, 0x0B0C0E)
        case .muted: (0xA6A6A6, 0x555A63)
        case .promptHint: (0xBDBDBD, 0x555A63)
        case .accentFill: (0xFFFFFF, 0x1F2126)
        case .onAccent: (0x000000, 0xFFFFFF)
        case .shade: (0x8C8C8C, 0xA6A6A6)
        case .attention: (0x58ABFF, 0x0064CC)
        case .good: (0x86C79A, 0x1B6E3F)
        case .bad: (0xE39187, 0xAD3527)
        case .badSoft: (0xC79A94, 0x854F49)
        case .botSky: (0x7FB4E0, 0x1B659F)
        case .botViolet: (0xB79BE8, 0x6646BC)
        case .botTeal: (0x6FC7C1, 0x15716A)
        case .botRose: (0xE59BC0, 0xA83671)
        case .botLime: (0xB5C86A, 0x566810)
        case .botOrchid: (0xD97FD9, 0x972F97)
        case .botIndigo: (0x8E8EBE, 0x0B2285)
        case .botIce: (0xA3EDF7, 0x104A52)
        case .botStraw: (0xF2F06E, 0x563F07)
        case .botPlum: (0xA882A6, 0x491B4C)
        case .botMoss: (0x8D9607, 0x20340C)
        case .botLilac: (0xC8C8F8, 0x443E6B)
        case .markLink: (0xCDD2DB, 0x3C424C)
        case .codeKeyword: (0xBE9CEC, 0x7440BC)
        case .codeName: (0x8FB8F0, 0x215DA8)
        case .codeString: (0xC6CF92, 0x596412)
        case .codeNumber: (0xDFA8CC, 0xA13D79)
        case .stage: (0x000000, 0x000000)
        case .onStage: (0xF6F6F8, 0xF6F6F8)
        }
    }

    /// How much of it covers what's under it: all, but for an outline.
    var cover: (dark: Double, light: Double) {
        self == .fieldEdge ? (0.24, 0.18) : (1, 1)
    }

    func resolve(in environment: EnvironmentValues) -> Color {
        color(environment.colorScheme)
    }

    func color(_ scheme: ColorScheme) -> Color {
        let isDark = scheme == .dark
        let hex = isDark ? values.dark : values.light
        let part = { (shift: UInt32) in Double(hex >> shift & 0xFF) / 255 }
        return Color(
            .sRGB, red: part(16), green: part(8), blue: part(0),
            opacity: isDark ? cover.dark : cover.light)
    }

    #if os(iOS)
        /// For a control of UIKit's, which keeps the look it was made with:
        /// this follows the phone's appearance by itself.
        var inUIKit: UIColor {
            UIColor { traits in
                UIColor(color(traits.userInterfaceStyle == .dark ? .dark : .light))
            }
        }
    #endif

    init(_ hue: Hue) {
        self =
            switch hue {
            case .sky: .botSky
            case .violet: .botViolet
            case .teal: .botTeal
            case .rose: .botRose
            case .lime: .botLime
            case .orchid: .botOrchid
            case .indigo: .botIndigo
            case .ice: .botIce
            case .straw: .botStraw
            case .plum: .botPlum
            case .moss: .botMoss
            case .lilac: .botLilac
            }
    }

    /// A state's mark, which alone has its color. What failed has its own,
    /// a softer red, in every place.
    init(markOf standing: Standing) {
        self = standing.mark == .failed ? Self.failed : Paint(markOf: standing.tone)
    }

    /// The one color of the mark of what failed, wherever it stands.
    static let failed = Paint.badSoft

    init(markOf tone: Standing.Tone) {
        self =
            switch tone {
            case .accent: .attention
            case .good: .good
            case .muted: .muted
            case .bad: .bad
            }
    }

    /// A state's word: near white where it needs you or went wrong.
    init(wordOf tone: Standing.Tone) {
        self =
            switch tone {
            case .accent, .bad: .text
            case .good, .muted: .muted
            }
    }
}

/// The colors of a bot's face, the same in light and dark: its hue, livelier
/// than its name's, with the tones made of it.
struct CreatureTones {
    let body: UInt32

    init(_ hue: Hue) {
        body =
            switch hue {
            case .sky: 0x5AA7F0
            case .violet: 0xA184F2
            case .teal: 0x3CC9B8
            case .rose: 0xF284B4
            case .lime: 0xA9D155
            case .orchid: 0xD97BE4
            case .indigo: 0x7484F5
            case .ice: 0x8FDDF2
            case .straw: 0xF0D75E
            case .plum: 0xBE6A9E
            case .moss: 0x7FB457
            case .lilac: 0xBDB3F5
            }
    }

    subscript(ink: Creature.Ink) -> Color {
        switch ink {
        case .body: Self.color(body)
        case .light: Self.color(body).mix(with: .white, by: 0.34)
        case .shade: Self.color(body).mix(with: Self.color(0x0D0833), by: 0.26)
        case .dark: Self.color(0x14141E)
        case .glint: .white
        }
    }

    private static func color(_ value: UInt32) -> Color {
        Color(
            .sRGB, red: Double(value >> 16 & 0xFF) / 0xFF, green: Double(value >> 8 & 0xFF) / 0xFF,
            blue: Double(value & 0xFF) / 0xFF)
    }
}
