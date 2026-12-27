/// A bot's face: eight by seven square pixels, by row, `true` where one is
/// drawn. The two eyes are holes.
public struct Pixels: Hashable, Sendable {
    public static let width = 8
    public static let height = 7

    public let rows: [[Bool]]

    init(_ rows: String) {
        self.rows = rows.split(separator: "/").map { $0.map { $0 == "X" } }
    }
}

extension Pixels {
    /// What each bot looks like until the Mac sends its face (card #204).
    /// They're placeholders, and this table is the only place that has them.
    static let known: [(bot: String, pixels: Pixels)] = [
        ("lead", Pixels("...XX.../...XX.../XXXXXXXX/XX.XX.XX/XX.XX.XX/XXXXXXXX/.XXXXXX.")),
        ("developer", Pixels("X......X/XX....XX/XXXXXXXX/XX.XX.XX/XX.XX.XX/XXXXXXXX/.XXXXXX.")),
        ("mobile", Pixels(".X....X./.X....X./XXXXXXXX/XX.XX.XX/XX.XX.XX/XXXXXXXX/XXXXXXXX")),
        ("qa", Pixels("..XXXX../.XXXXXX./XXXXXXXX/XX.XX.XX/XX.XX.XX/XXXXXXXX/X.X..X.X")),
        ("reviewer", Pixels("XX....XX/XX....XX/XXXXXXXX/XX.XX.XX/XX.XX.XX/XXXXXXXX/.XXXXXX.")),
        ("designer", Pixels("......../XXXXXXXX/XXXXXXXX/XX.XX.XX/XX.XX.XX/XXXXXXXX/.XXXXXX.")),
        ("writer", Pixels("..XXXX../.XXXXXX./XXXXXXXX/XX.XX.XX/XX.XX.XX/XXXXXXXX/.X....X.")),
        ("support", Pixels(".X....X./.X....X./XXXXXXXX/XX.XX.XX/XX.XX.XX/XXXXXXXX/XX....XX")),
        ("retro-bot", Pixels("XX....XX/XX....XX/XXXXXXXX/XX.XX.XX/XX.XX.XX/XXXXXXXX/XXXXXXXX")),
    ]

    /// The Bots tab's, the same in every factory.
    public static let ofBots = of("developer") ?? known[0].pixels

    private static func of(_ bot: String) -> Pixels? {
        known.first { $0.bot == bot }?.pixels
    }

    /// A bot that's in the table has its own. Each other one, in the
    /// factory's order, takes the next that no bot there has, and only once
    /// all are taken one that's there twice.
    static func all(bots: [String]) -> [String: Pixels] {
        var shapes: [String: Pixels] = [:]
        for bot in bots { shapes[bot] = of(bot) }
        let free = known.map(\.pixels).filter { !shapes.values.contains($0) }
        let from = free.isEmpty ? known.map(\.pixels) : free
        for (at, bot) in bots.filter({ shapes[$0] == nil }).enumerated() {
            shapes[bot] = at < from.count ? from[at] : known[(at - from.count) % known.count].pixels
        }
        return shapes
    }
}

/// What a bot looks like.
public struct Look: Hashable, Sendable {
    public var pixels: Pixels
    public var hue: Hue
}

/// The looks of a factory's bots.
public struct Looks: Hashable, Sendable {
    private var looks: [String: Look] = [:]

    /// A bot's hue is the one it has on the Mac. `hues` are those of a
    /// made-up factory, which has no Mac to agree with.
    public init(bots: [String], hues: [String: Hue] = [:]) {
        let (shapes, sparks) = (Pixels.all(bots: bots), Sparks(bots: bots))
        for bot in bots {
            guard let shape = shapes[bot], let hue = hues[bot] ?? sparks[bot]?.hue else { continue }
            looks[bot] = Look(pixels: shape, hue: hue)
        }
    }

    /// None for a bot the factory no longer has.
    public subscript(bot: String) -> Look? {
        looks[bot]
    }
}
