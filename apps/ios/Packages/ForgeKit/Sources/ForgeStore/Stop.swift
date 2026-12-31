import ForgeLink

/// Why the app doesn't go on by itself: one screen covers all the others
/// until a connection opens (docs/spec-ios.md §4.7, §5.16, §10.1).
public struct Stop: Hashable, Sendable {
    public enum Kind: Hashable, Sendable {
        case notLetIn, wrongMac
        /// Which end is too old, and forged's words for it.
        case update(Why.Side, words: String)
    }

    public var kind: Kind
    /// Whether it's being tried once more.
    public internal(set) var isTrying = false
    /// Why the last try didn't even get so far. What's under the screen stays
    /// covered.
    public internal(set) var reach: Reach?

    /// None for an end after which the app may show what it has.
    init?(_ why: Why) {
        switch why {
        case .notLetIn: kind = .notLetIn
        case .wrongMac: kind = .wrongMac
        case .update(let side, let words): kind = .update(side, words: words)
        case .macAway, .relayAway, .offline, .tooMany, .left, .unknown: return nil
        }
    }
}
