public import struct Foundation.URL

/// What a bot's finished work looks like, for somebody who doesn't read code:
/// a sentence, pictures from before and after, and what was tried.
public struct Proof: Hashable, Sendable, Identifiable {
    /// Something that was tried in the product, and whether it worked.
    public struct Check: Hashable, Sendable {
        public var words: String
        public var isGood: Bool

        public init(_ words: String, isGood: Bool) {
            (self.words, self.isGood) = (words, isGood)
        }
    }

    /// The card's number.
    public var id: Int
    public var title: String
    public var bot: String
    /// What's different now, in a sentence.
    public var words: String
    /// None for something that wasn't there before.
    public var before: URL?
    public var after: URL
    public var checks: [Check]

    public init(
        card: Int, title: String, bot: String, words: String, before: URL?, after: URL,
        checks: [Check]
    ) {
        (id, self.title, self.bot, self.words) = (card, title, bot, words)
        (self.before, self.after, self.checks) = (before, after, checks)
    }
}
