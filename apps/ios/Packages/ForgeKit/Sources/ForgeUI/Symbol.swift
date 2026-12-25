import ForgeStore
import ForgeText
import SwiftUI

/// The SF Symbols of apps/ios/DESIGN.md these screens use.
enum Symbol: String, CaseIterable {
    case bots = "bubble.left.and.bubble.right"
    case botsChosen = "bubble.left.and.bubble.right.fill"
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
    case macAway = "moon.fill"
    case relayAway = "network.slash"
    case offline = "wifi.slash"
    case tooMany = "clock"
    case settings = "gearshape"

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

    /// How large it's drawn in a line of text, against the text: a line that
    /// makes a mark needs more room than a filled one.
    var share: CGFloat {
        switch self {
        case .failed, .done: 0.74
        case .opens: 0.8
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
        default: 0
        }
    }
}
