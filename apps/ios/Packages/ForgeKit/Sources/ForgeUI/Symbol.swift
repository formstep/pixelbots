import ForgeStore
import ForgeText
import SwiftUI

/// The icons of apps/ios/DESIGN.md these screens draw: one family,
/// Microsoft's Fluent System Icons, regular for what rests and filled for
/// the chosen tab and the small marks that need it. Each is a character of
/// its font, so it stands in a line of text as a letter does. A case's value
/// is Fluent's name for it, with `-filled` where it's the filled cut. Four
/// marks of a state are the app's own, in pixels (`pixels`).
///
/// This file is the one place that says which icon a use has: another set
/// is swapped in here, in `Faces` and in DESIGN.md's table.
enum Symbol: String, CaseIterable {
    case chat = "chat-multiple"
    case phoneChat = "chat"
    case phoneChatChosen = "chat-filled"
    /// A project's cards.
    case projects = "board"
    case projectsChosen = "board-filled"
    case asks = "mail-inbox"
    /// What the bots finished, as pictures.
    case results = "image"
    /// What happened, the last first.
    case activity = "history"
    case used = "data-pie"
    /// The tab that's in front has its symbol filled.
    case chatChosen = "chat-multiple-filled"
    case asksChosen = "mail-inbox-filled"
    case resultsChosen = "image-filled"
    case activityChosen = "history-filled"
    case usedChosen = "data-pie-filled"
    /// The chat that's always first.
    case pinned = "pin-filled"
    case goes = "circle-filled"
    case done = "checkmark"
    case failed = "crack"
    case works = "tiles"
    case waits = "field"
    case stopped = "stop-filled"
    case warns = "warning"
    case opens = "chevron-right"
    /// With `opens`, the handle of the line between two pictures.
    case back = "chevron-left"
    case menu = "chevron-down"
    case noBot = "circle-hint"
    case project = "number-symbol"
    case macAway = "weather-moon-filled"
    case relayAway = "cloud-off"
    case offline = "wifi-off"
    case tooMany = "clock"
    case add = "add"
    case talk = "mic"
    case send = "arrow-up"
    case newest = "arrow-down"
    case onMac = "laptop"
    /// The way to the Mac, and what isn't opened.
    case locked = "lock-closed-filled"
    case scan = "qr-code"
    /// The Mac app's own buttons, rows and settings.
    case search = "search"
    case close = "dismiss"
    case choices = "chevron-up-down"
    case pin = "pin"
    case server = "plug-connected"
    case secret = "key"
    case people = "people"
    case again = "arrow-clockwise"
    case model = "brain"
    case mac = "desktop"
    case starts = "flash"
    case book = "book"
    case decision = "certificate"
    case brief = "clipboard-text-ltr"
    case product = "box"
    case design = "paint-brush"
    case document = "document"
    case folder = "folder"
    case phone = "phone"
    case larger = "arrow-maximize"
    case sidebar = "panel-left"
    case otherMac = "phone-laptop"
    case look = "eye"
    case settings = "settings"

    /// The same arrow, named for the navigation action instead of Send.
    static let previous = Self.send

    init(_ mark: Standing.Mark) {
        self =
            switch mark {
            case .asks: .waits
            case .works: .works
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

    /// The filled cut: the chosen tab, and the marks that read at a small
    /// size only when they're filled.
    var isFilled: Bool {
        rawValue.hasSuffix(Self.filled)
    }

    private static let filled = "-filled"

    /// The size Fluent drew it for. Each icon has a drawing for several: a
    /// mark beside words takes the one for 16, whose lines are heavier
    /// against its square, a tab and a button the one for 24 or 20.
    var cut: Int {
        switch self {
        case .phoneChat, .phoneChatChosen, .chat, .projects, .projectsChosen, .asks, .results, .activity, .used, .chatChosen, .asksChosen,
            .resultsChosen, .activityChosen, .usedChosen:
            24
        case .noBot, .project, .offline, .add, .talk, .send, .newest, .onMac, .scan: 20
        default: 16
        }
    }

    /// The pixels of one that's the app's own.
    var pixels: PixelMark? {
        switch self {
        case .works: .tiles
        case .failed: .crack
        case .waits: .field
        case .warns: .warning
        default: nil
        }
    }

    /// Its character in its cut's font, as version 1.1.348 has them
    /// (`ic_fluent_<name>_<cut>_regular` or `_filled` in the fonts' lists).
    /// The two fonts number their icons apart. None for one of the app's own.
    var glyph: Unicode.Scalar? {
        switch self {
        case .works, .failed, .waits, .warns: nil
        case .chat: "\u{F8D3}"
        case .phoneChat, .phoneChatChosen: "\u{F287}"
        case .projects, .projectsChosen: "\u{F1E3}"
        case .asks: "\u{F515}"
        case .results: "\u{F489}"
        case .activity: "\u{F47F}"
        case .used: "\u{F345}"
        case .chatChosen: "\u{F8EB}"
        case .asksChosen: "\u{F51F}"
        case .resultsChosen: "\u{F490}"
        case .activityChosen: "\u{F486}"
        case .usedChosen: "\u{F345}"
        case .pinned: "\u{F60A}"
        case .goes: "\u{F2BA}"
        case .done: "\u{E305}"
        case .stopped: "\u{F741}"
        case .opens: "\u{F2AF}"
        case .back: "\u{F2A9}"
        case .menu: "\u{F2A2}"
        case .noBot: "\u{F0111}"
        case .project: "\u{F57D}"
        case .macAway: "\u{EE44}"
        case .relayAway: "\u{E3A7}"
        case .offline: "\u{EE59}"
        case .tooMany: "\u{F2DC}"
        case .add: "\u{F109}"
        case .talk: "\u{E7F9}"
        case .send: "\u{F19B}"
        case .newest: "\u{F148}"
        case .onMac: "\u{F4C3}"
        case .locked: "\u{E79C}"
        case .scan: "\u{E9EC}"
        case .search: "\u{EA7C}"
        case .close: "\u{F368}"
        case .choices: "\u{E32E}"
        case .pin: "\u{F600}"
        case .server: "\u{F0393}"
        case .secret: "\u{E740}"
        case .people: "\u{F5A7}"
        case .again: "\u{E0AA}"
        case .model: "\u{F0C6B}"
        case .mac: "\u{F358}"
        case .starts: "\u{E617}"
        case .book: "\u{F0388}"
        case .decision: "\u{F0BB}"
        case .brief: "\u{F0C0}"
        case .product: "\u{E1BA}"
        case .design: "\u{F591}"
        case .document: "\u{E4D7}"
        case .folder: "\u{E643}"
        case .phone: "\u{F6EE}"
        case .larger: "\u{F15E}"
        case .sidebar: "\u{E8AF}"
        case .otherMac: "\u{E960}"
        case .look: "\u{E5F1}"
        case .settings: "\u{F6A8}"
        }
    }

    /// The font it's a character of.
    var face: String {
        isFilled ? Faces.filledIcons : Faces.icons
    }

    /// At a size of its own, which doesn't grow with the text. VoiceOver
    /// passes over it: a word beside it, or its button's label, says it.
    func drawn(_ size: CGFloat) -> Text {
        if let pixels { return Text(pixels, pixel: Pixel.of(size)) }
        return text.font(Self.font(face, fixedSize: size))
    }

    /// As it's drawn beside words of that style.
    func drawn(beside face: Typeface, _ measures: Measures) -> Text {
        if pixels != nil { return drawn(marking: face, measures) }
        return text.font(measures.icon(self.face, face, share: share))
    }

    /// As the mark of a state is drawn, before its word: its middle in the
    /// middle of the small letters.
    func drawn(marking face: Typeface, _ measures: Measures) -> Text {
        let size = measures.scale(face).size
        if let pixels {
            let pixel = Pixel.of(size * share)
            // Whole points, and the higher ones where two are as near.
            let under = CGFloat(pixels.high) * pixel / 2 - size * Self.smallMiddle
            return Text(pixels, pixel: pixel).baselineOffset(-(under - 0.5).rounded(.up))
        }
        return drawn(beside: face, measures).baselineOffset(size * rise)
    }

    private var text: Text {
        // Read as nothing: its character has no name.
        let silent: Text = Text(verbatim: glyph.map(String.init) ?? "").accessibilityLabel(Text(verbatim: ""))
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
        case .scan, .phoneChat, .phoneChatChosen: Fixed.buttonSymbol
        case .works, .failed, .waits, .warns: 0.9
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
        case .done: 0.56
        case .works, .failed, .waits, .warns: 1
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
    /// middle of an icon's square is over the line, each against its size:
    /// Fluent's fonts stand every square on the line.
    private static let smallMiddle: CGFloat = 0.25
    private static let squareMiddle: CGFloat = 0.5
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
