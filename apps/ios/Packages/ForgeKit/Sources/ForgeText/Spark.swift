import ForgeWire

// A port of crates/forge/src/tui/view/avatar.rs. Its fixture,
// crates/forge/tests/phone/sparks.json, keeps the two the same.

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

/// A bot's avatar: three cells whose shape says what the bot does.
public struct Avatar: Hashable, Sendable {
    public enum Side: Hashable, Sendable {
        case empty
        /// `·`, in the bot's hue: it works.
        case dot
        /// `…`, muted: it's queued.
        case queued
        /// `■`: it was interrupted.
        case interrupted

        public var shown: Character {
            switch self {
            case .empty: " "
            case .dot: "·"
            case .queued: "…"
            case .interrupted: "■"
            }
        }
    }

    public var before: Side = .empty
    public var after: Side = .empty
    public var center: Character
    /// None is muted: the factory no longer has the bot.
    public var hue: Hue?

    public init(_ look: Look?, _ status: Word<BotStatus>) {
        guard let look else {
            center = "·"
            return
        }
        center = look.center
        hue = look.hue
        switch status {
        case .known(.running): (before, after) = (.dot, .dot)
        case .known(.queued): after = .queued
        case .known(.interrupted): after = .interrupted
        case .known(.idle), .known(.waiting), .other: break
        }
    }

    public var spins: Bool {
        before == .dot
    }
}
