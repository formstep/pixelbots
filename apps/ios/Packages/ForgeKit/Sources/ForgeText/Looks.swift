import ForgeWire

/// What a bot looks like. The Mac sends both by number; one from a newer
/// Mac that this app doesn't know is taken modulo how many it has.
public struct Look: Hashable, Sendable {
    public var shape: FaceShape
    public var hue: Hue
    /// The same bot in the Mac app, which has twice as many.
    public var creature: Creature

    public init(shape: FaceShape, hue: Hue) {
        (self.shape, self.hue) = (shape, hue)
        creature = .all[FaceShape.allCases.firstIndex(of: shape) ?? 0]
    }

    public init(_ face: Face) {
        shape = numbered(face.shape)
        hue = numbered(face.hue)
        creature = .numbered(face.shape)
    }
}

private func numbered<Kind: CaseIterable>(_ number: UInt) -> Kind
where Kind.AllCases == [Kind] {
    let all = Kind.allCases
    return all[Int(number % UInt(all.count))]
}

/// The colors bots have between them, in the Mac's order.
public enum Hue: CaseIterable, Sendable {
    case sky, violet, teal, rose, lime, orchid, indigo, ice, straw, plum, moss, lilac
}

/// The looks of a factory's bots.
public struct Looks: Hashable, Sendable {
    private let looks: [String: Look]

    public init(_ bots: [BotInfo]) {
        looks = Dictionary(bots.map { ($0.id, Look($0.face)) }) { first, _ in first }
    }

    /// None for a bot the factory no longer has.
    public subscript(bot: String) -> Look? {
        looks[bot]
    }
}
