import ForgeStore
import ForgeText
import SwiftUI

/// The SF Symbols of apps/ios/DESIGN.md these screens use.
enum Symbol: String, CaseIterable {
    case chats = "bubble.left.and.bubble.right"
    case chatsChosen = "bubble.left.and.bubble.right.fill"
    case board = "rectangle.split.3x1"
    case boardChosen = "rectangle.split.3x1.fill"
    case factory = "building.2"
    case factoryChosen = "building.2.fill"
    case asks = "diamond.fill"
    case goes = "circle.fill"
    case done = "checkmark"
    case failed = "xmark"
    case stopped = "stop.fill"
    case warns = "exclamationmark"
    case opens = "chevron.right"
    case menu = "chevron.down"
    case noBot = "circle.dashed"
    case project = "number"
    case macAway = "moon.fill"
    case relayAway = "network.slash"
    case offline = "wifi.slash"
    case tooMany = "clock"
    case settings = "gearshape"
    case add = "plus"
    case send = "arrow.up"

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

    var image: Image {
        Image(systemName: rawValue)
    }

    /// A symbol made of lines looks thinner than the words beside it at
    /// their weight. The others have the text's.
    private var weight: Font.Weight? {
        switch self {
        case .failed, .done, .opens, .menu: .semibold
        default: nil
        }
    }

    /// As it's drawn beside words of that style.
    func font(beside face: Typeface, _ measures: Measures) -> Font {
        let font = measures.font(face).scaled(by: share)
        return weight.map(font.weight) ?? font
    }

    /// How large it's drawn in a line of text, against the text: a line that
    /// makes a mark needs more room than a filled one.
    private var share: CGFloat {
        switch self {
        case .failed, .done: 0.74
        case .opens: 0.6
        case .menu: 0.48
        case .goes: 0.43
        case .stopped: 0.5
        default: 0.6
        }
    }

    /// How far a small mark is raised to stand in the middle of the words,
    /// against the text.
    var rise: CGFloat {
        switch self {
        case .goes, .stopped: 0.13
        case .menu: 0.09
        default: 0
        }
    }
}
