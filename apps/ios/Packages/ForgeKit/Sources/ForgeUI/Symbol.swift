import ForgeStore
import ForgeText
import SwiftUI

/// The icons of apps/ios/DESIGN.md these screens draw: one family, Phosphor,
/// at one weight. Each is a character of its font, so it stands in a line of
/// text as a letter does. A case's value is Phosphor's name for it, with
/// `-fill` where it's the filled cut.
enum Symbol: String, CaseIterable {
    case chat = "chats"
    /// A project's cards.
    case projects = "kanban"
    case asks = "tray"
    /// What the bots finished, as pictures.
    case results = "image"
    /// What happened, the last first.
    case activity = "clock-counter-clockwise"
    case used = "chart-pie-slice"
    /// The tab that's in front has its symbol filled.
    case chatChosen = "chats-fill"
    case asksChosen = "tray-fill"
    case resultsChosen = "image-fill"
    case activityChosen = "clock-counter-clockwise-fill"
    case usedChosen = "chart-pie-slice-fill"
    /// The chat that's always first.
    case pinned = "push-pin-fill"
    case goes = "circle-fill"
    case done = "check"
    case failed = "warning-circle"
    case stopped = "stop-fill"
    case warns = "exclamation-mark"
    case opens = "caret-right"
    /// With `opens`, the handle of the line between two pictures.
    case back = "caret-left"
    case menu = "caret-down"
    case noBot = "circle-dashed"
    case project = "hash"
    case macAway = "moon-fill"
    case relayAway = "cloud-slash"
    case offline = "wifi-slash"
    case tooMany = "clock"
    case add = "plus"
    case talk = "microphone-fill"
    case send = "arrow-up"
    case newest = "arrow-down"
    case onMac = "laptop"
    /// The way to the Mac, and what isn't opened.
    case locked = "lock-fill"
    case scan = "qr-code"

    /// The same arrow, named for the navigation action instead of Send.
    static let previous = Self.send

    init(_ mark: Standing.Mark) {
        self =
            switch mark {
            case .asks: .asks
            case .goes: .goes
            case .stopped: .stopped
            case .failed: .failed
            case .done: .done
            case .warns: .warns
            }
    }

    init(_ reach: Reach.Kind) {
        self =
            switch reach {
            case .macAway: .macAway
            case .relayAway: .relayAway
            case .offline: .offline
            case .tooMany: .tooMany
            }
    }

    /// The filled cut: the marks that read at a small size only when they're
    /// filled.
    var isFilled: Bool {
        rawValue.hasSuffix(Self.filled)
    }

    private static let filled = "-fill"

    /// Its character, the same in both of Phosphor's fonts, as version
    /// 2.1.2 has them.
    var glyph: Unicode.Scalar {
        switch self {
        case .chat, .chatChosen: "\u{E17C}"
        case .projects: "\u{EB54}"
        case .asks, .asksChosen: "\u{E4AA}"
        case .results, .resultsChosen: "\u{E2CA}"
        case .activity, .activityChosen: "\u{E1A0}"
        case .used, .usedChosen: "\u{E15A}"
        case .pinned: "\u{E3E2}"
        case .goes: "\u{E18A}"
        case .done: "\u{E182}"
        case .failed: "\u{E4E2}"
        case .stopped: "\u{E46C}"
        case .warns: "\u{EE44}"
        case .opens: "\u{E13A}"
        case .back: "\u{E138}"
        case .menu: "\u{E136}"
        case .noBot: "\u{E602}"
        case .project: "\u{E2A2}"
        case .macAway: "\u{E330}"
        case .relayAway: "\u{E1B6}"
        case .offline: "\u{E4F2}"
        case .tooMany: "\u{E19A}"
        case .add: "\u{E3D4}"
        case .talk: "\u{E326}"
        case .send: "\u{E08E}"
        case .newest: "\u{E03E}"
        case .onMac: "\u{E586}"
        case .locked: "\u{E2FA}"
        case .scan: "\u{E3E6}"
        }
    }

    /// The font it's a character of.
    var face: String {
        isFilled ? Faces.filledIcons : Faces.icons
    }

    /// At a size of its own, which doesn't grow with the text. VoiceOver
    /// passes over it: a word beside it, or its button's label, says it.
    func drawn(_ size: CGFloat) -> Text {
        text.font(Self.font(face, fixedSize: size))
    }

    /// As it's drawn beside words of that style.
    func drawn(beside face: Typeface, _ measures: Measures) -> Text {
        text.font(measures.icon(self.face, face, share: share))
    }

    /// As the mark of a state is drawn, before its word: its middle in the
    /// middle of the small letters.
    func drawn(marking face: Typeface, _ measures: Measures) -> Text {
        drawn(beside: face, measures).baselineOffset(measures.scale(face).size * rise)
    }

    private var text: Text {
        // Read as nothing: its character has no name.
        let silent: Text = Text(verbatim: String(glyph)).accessibilityLabel(Text(verbatim: ""))
        return silent
    }

    static func font(_ face: String, fixedSize: CGFloat) -> Font {
        Faces.register()
        return .custom(face, fixedSize: fixedSize)
    }

    /// How large its square is against the text beside it. Each fills
    /// another part of the square, and a line that makes a mark needs more
    /// room than a filled one.
    var share: CGFloat {
        switch self {
        case .asks: 1
        case .onMac: 1.3
        case .locked: 1.1
        case .scan: Fixed.buttonSymbol
        case .failed: 0.86
        case .done: 0.8
        case .opens: 0.78
        case .stopped, .menu, .project: 0.66
        case .goes: 0.54
        default: 0.8
        }
    }

    /// How large its square is in a row's lead, against `leadSize`: a
    /// picture fills the column, a mark is lighter.
    var leadShare: CGFloat {
        switch self {
        case .done, .warns: 0.56
        case .failed: 0.68
        case .noBot: 0.62
        case .project: 0.5
        default: 0.7
        }
    }

    /// How far the mark of a state is raised, against the text, to have its
    /// middle in the middle of the small letters beside it. The font puts
    /// the middle of every icon's square at one height over the line.
    var rise: CGFloat {
        Self.smallMiddle - Self.squareMiddle * share
    }

    /// Half of how high a small letter of the sans is, and how far the
    /// middle of an icon's square is over the line, each against its size.
    private static let smallMiddle: CGFloat = 0.25
    private static let squareMiddle: CGFloat = 0.4375
}

/// The symbols of what the system draws itself: a menu's rows, a sheet's
/// button, and Face ID. They're SF Symbols, as everything else in
/// those is the system's.
enum SystemSymbol: String, CaseIterable {
    case settings = "gearshape"
    case pairAgain = "qrcode"
    case warns = "exclamationmark"
    case close = "xmark"
    case faceId = "faceid"
    case touchId = "touchid"
    case update = "arrow.down.circle"

    var image: Image {
        Image(systemName: rawValue)
    }

    /// Before the words of a button that does more than they say.
    func inButton(_ measures: Measures) -> some View {
        image
            .font(.system(size: measures.body.size * Fixed.buttonSymbol))
            .accessibilityHidden(true)
    }
}
