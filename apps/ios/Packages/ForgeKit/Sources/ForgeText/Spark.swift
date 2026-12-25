// A port of what crates/forge/src/tui/view/avatar.rs gives each bot. Its
// fixture, crates/forge/tests/phone/sparks.json, keeps the two the same. The
// cells either side, which say on the Mac what a bot does, aren't used here.

/// The colors bots have between them, in the terminal's order.
public enum Hue: Int, CaseIterable, Sendable {
    case sky, violet, teal, rose, lime, orchid
}

/// What a bot's spark looks like.
public struct Look: Hashable, Sendable {
    public var center: Character
    public var hue: Hue
}

/// The looks of a factory's bots.
public struct Sparks: Hashable, Sendable {
    private static let centers: [Character] = [
        "✻", "✶", "✽", "✢", "❋", "✺", "✷", "❉", "✦", "✹", "✤", "❊",
    ]
    /// A working spark's frames.
    public static let spin: [Character] = ["✢", "✶", "✻", "✽", "✻", "✶", "✢", "·"]

    private var looks: [String: Look] = [:]

    /// Each bot's look is from its id, moved on to the next free center and
    /// hue when an earlier bot has them.
    public init(bots: [String]) {
        var centers: [Int] = []
        var hues: [Int] = []
        for bot in bots {
            let hash = Self.hash(bot)
            let count = Self.centers.count
            let center = Self.free(from: hash % count, of: count, taken: centers)
            let hue = Self.free(
                from: hash / count % Hue.allCases.count, of: Hue.allCases.count, taken: hues)
            centers.append(center)
            hues.append(hue)
            looks[bot] = looks[bot] ?? Look(center: Self.centers[center], hue: Hue.allCases[hue])
        }
    }

    /// None for a bot the factory no longer has.
    public subscript(bot: String) -> Look? {
        looks[bot]
    }

    /// FNV-1a: the same number for an id on every Mac and phone.
    private static func hash(_ id: String) -> Int {
        var hash: UInt64 = 0xcbf2_9ce4_8422_2325
        for byte in id.utf8 {
            hash ^= UInt64(byte)
            hash &*= 0x0000_0100_0000_01b3
        }
        return Int(hash % 1_000_003)
    }

    private static func free(from start: Int, of count: Int, taken: [Int]) -> Int {
        let places = (0..<count).lazy.map { (start + $0) % count }
        return places.first { !taken.contains($0) } ?? start % count
    }
}
