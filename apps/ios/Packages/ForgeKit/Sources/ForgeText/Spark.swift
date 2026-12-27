// A port of what crates/forge/src/tui/view/avatar.rs gives each bot. Its
// fixture, crates/forge/tests/phone/sparks.json, keeps the two the same. The
// cells either side, which say on the Mac what a bot does, aren't used here.

/// The colors bots have between them, in the terminal's order.
public enum Hue: Int, CaseIterable, Sendable {
    case sky, violet, teal, rose, lime, orchid
}

/// The sparks of a factory's bots. The phone draws a face and not a spark:
/// what it takes from here is each bot's hue, which is free only where the
/// Mac's rule finds it free.
struct Sparks: Hashable, Sendable {
    struct Spark: Hashable, Sendable {
        var center: Character
        var hue: Hue
    }

    private static let centers: [Character] = [
        "✻", "✶", "✽", "✢", "❋", "✺", "✷", "❉", "✦", "✹", "✤", "❊",
    ]

    private var sparks: [String: Spark] = [:]

    /// Each bot's spark is from its id, moved on to the next free center and
    /// hue when an earlier bot has them.
    init(bots: [String]) {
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
            sparks[bot] =
                sparks[bot] ?? Spark(center: Self.centers[center], hue: Hue.allCases[hue])
        }
    }

    /// None for a bot the factory no longer has.
    subscript(bot: String) -> Spark? {
        sparks[bot]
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
