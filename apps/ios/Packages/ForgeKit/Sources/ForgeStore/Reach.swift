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
    /// When it last couldn't be reached.
    public var at: Date
    /// When what's on screen was last true. None before anything was read.
    public var stoodAt: Date?

    private static let pause: TimeInterval = 60

    /// None where a screen of its own says why, which comes with the
    /// milestone that can lead there, and where the app left by itself.
    init?(_ why: Why, at: Date, stoodAt: Date?) {
        switch why {
        case .macAway: kind = .macAway
        case .relayAway: kind = .relayAway
        case .offline: kind = .offline
        case .tooMany: kind = .tooMany
        case .notLetIn, .wrongMac, .update, .left: return nil
        }
        self.at = at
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
            return "Trying again at \(clock(at + Self.pause))."
        }
        let why = "It may be asleep or off, or Forge isn't running."
        let age = stoodAt.map { "This is how things stood at \(clock($0))." }
        return [kind == .macAway ? why : nil, age].compactMap(\.self).joined(separator: " ")
    }
}
