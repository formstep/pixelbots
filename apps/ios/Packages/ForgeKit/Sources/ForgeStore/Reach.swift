import ForgeLink
import ForgeText
import Foundation

/// The reach line: that the Mac isn't reached, and how old the screen is
/// (docs/spec-ios.md §4.3).
public struct Reach: Hashable, Sendable {
    public enum Kind: Hashable, Sendable {
        case macAway, relayAway, offline, tooMany
    }

    public var kind: Kind
    /// When it's tried again after too much was sent. None under a `Stop`,
    /// where you try again yourself. The other waits are too short to say,
    /// and a try that fails as the last one did changes nothing here.
    public var againAt: Date?
    /// When what's on screen was last true. None before anything was read.
    public var stoodAt: Date?

    private static let pause = TimeInterval(Patience().tooMany.components.seconds)

    /// None where a screen of its own says why (`Stop`), where the app left by
    /// itself, and where it isn't known yet.
    init?(_ why: Why, at: Date, stoodAt: Date?, goesOn: Bool = true) {
        switch why {
        case .macAway: kind = .macAway
        case .relayAway: kind = .relayAway
        case .offline: kind = .offline
        case .tooMany:
            kind = .tooMany
            if goesOn { againAt = at + Self.pause }
        case .notLetIn, .wrongMac, .update, .left, .unknown: return nil
        }
        self.stoodAt = stoodAt
    }

    /// What's wrong.
    public var head: String {
        switch kind {
        case .macAway: "Your Mac isn't connected"
        case .relayAway: "The relay isn't answering"
        case .offline: "This phone is offline"
        case .tooMany: "Too much was sent at once"
        }
    }

    /// The muted words after it. Empty when there's nothing more to say.
    public func words(in calendar: Calendar) -> String {
        let clock = { (date: Date) in
            let moment = Moment(date, calendar: calendar)
            return moment.clock(moment.ms)
        }
        if kind == .tooMany {
            return againAt.map { "Trying again at \(clock($0))." }
                ?? "Wait a minute, then try again."
        }
        let why = "It may be asleep or off, or Pixelbots isn't running."
        return [kind == .macAway ? why : nil, age(in: calendar)].compactMap(\.self).joined(separator: " ")
    }

    func age(in calendar: Calendar) -> String? {
        stoodAt.map { date in
            let moment = Moment(date, calendar: calendar)
            return "This is how things stood at \(moment.clock(moment.ms))."
        }
    }
}
