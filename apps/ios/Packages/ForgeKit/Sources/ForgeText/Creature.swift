/// A bot's face as the apps draw it: the same outline as in the terminal, twice
/// as fine, with light on it, dark eyes and a mouth. The first twelve are the
/// shapes a face has always had, in the Mac's order; the rest are more of
/// their kind.
public struct Creature: Hashable, Sendable {
    /// What a pixel is painted with: a tone of the bot's hue, or its eyes'.
    public enum Ink: Hashable, Sendable {
        case light, body, shade, dark, glint
    }

    /// What it does for a moment. It never leaves its place.
    public enum Moment: Hashable, Sendable, CaseIterable {
        case still, shut, left, right
        /// Its mouth opens, or shuts if it's open.
        case mouth
        /// An ear twitches; one without ears stays as it is.
        case ear
    }

    public static let side = 16

    private enum Top: String {
        case flat = "......../XXXXXXXX"
        case horns = "X......X/XX....XX"
        case ears = "XX....XX/XX....XX"
        case round = "..XXXX../.XXXXXX."
        case feelers = ".X....X./.X....X."
        case tuft = "...XX.../.XXXXXX."
        case peak = "...XX.../XXXXXXXX"
        case crown = "X..XX..X/XXXXXXXX"
        case oneEar = "XX....../XXXXXXXX"
        case tall = ".XXXXXX./.XXXXXX."
        case spikes = ".X.XX.X./XXXXXXXX"
        case low = "......../.XXXXXX."

        /// Whether what stands up at its right can twitch.
        var twitches: Bool {
            switch self {
            case .horns, .ears, .feelers, .crown: true
            case .flat, .round, .tuft, .peak, .oneEar, .tall, .spikes, .low: false
            }
        }
    }

    private enum Feet: String {
        case legs = "XX....XX"
        case pins = ".X....X."
        case chin = ".XXXXXX."
        case tips = "X......X"
        case full = "XXXXXXXX"
        case point = "...XX..."
        case four = "X.X..X.X"
        case narrow = "..XXXX.."
    }

    private enum Mouth: Int, CaseIterable {
        case small, smile, flat, open

        var pixels: [(x: Int, y: Int)] {
            switch self {
            case .small: [(7, 11), (8, 11)]
            case .smile: [(6, 10), (7, 11), (8, 11), (9, 10)]
            case .flat: [(6, 11), (7, 11), (8, 11), (9, 11)]
            case .open: [(7, 10), (8, 10), (7, 11), (8, 11)]
            }
        }
    }

    private let top: Top
    private let feet: Feet
    private let mouth: Mouth

    private init(_ top: Top, _ feet: Feet, _ mouth: Mouth) {
        (self.top, self.feet, self.mouth) = (top, feet, mouth)
    }

    /// The one with this number; one that a newer Mac sends is one of these
    /// all the same.
    public static func numbered(_ number: UInt) -> Self {
        all[Int(number % UInt(all.count))]
    }

    /// Its place among all, by which it blinks at a time of its own.
    public var place: Int { Self.all.firstIndex(of: self) ?? 0 }

    public static let all: [Creature] = [
        // robot, hound, mouse, cat
        .init(.flat, .legs, .small), .init(.horns, .legs, .open),
        .init(.ears, .pins, .flat), .init(.horns, .chin, .smile),
        // block, squid, bear, fox
        .init(.flat, .chin, .smile), .init(.round, .tips, .small),
        .init(.ears, .full, .open), .init(.ears, .point, .flat),
        // chick, dome, bug, beetle
        .init(.round, .pins, .flat), .init(.round, .full, .smile),
        .init(.feelers, .chin, .small), .init(.feelers, .legs, .open),
        // The twelve more.
        .init(.tuft, .four, .open), .init(.crown, .chin, .flat),
        .init(.peak, .legs, .smile), .init(.spikes, .full, .small),
        .init(.oneEar, .pins, .small), .init(.tall, .legs, .open),
        .init(.low, .narrow, .flat), .init(.crown, .four, .smile),
        .init(.round, .four, .smile), .init(.ears, .narrow, .small),
        .init(.peak, .point, .open), .init(.feelers, .tips, .flat),
    ]

    // MARK: Its pixels

    /// Row by row; none where nothing is drawn.
    public func pixels(_ moment: Moment = .still) -> [[Ink?]] {
        let outline = rounded(doubled())
        var drawn = lit(outline)
        shadeEars(&drawn)
        if moment == .ear, top.twitches { twitch(&drawn) }
        drawEyes(moment, into: &drawn)
        let opens = mouth == .open ? Mouth.small : .open
        for (x, y) in (moment == .mouth ? opens : mouth).pixels { drawn[y][x] = .dark }
        return drawn
    }

    private func doubled() -> [[Bool]] {
        let rows = "\(top.rawValue)/XXXXXXXX/XXXXXXXX/XXXXXXXX/XXXXXXXX/\(feet.rawValue)"
            .split(separator: "/").map { $0.flatMap { [$0 == "X", $0 == "X"] } }
        let none = Array(repeating: false, count: Self.side)
        return [none] + rows.flatMap { [$0, $0] } + [none]
    }

    /// Without the pixels at its corners, but for thin feelers.
    private func rounded(_ rows: [[Bool]]) -> [[Bool]] {
        var softer = rows
        for y in rows.indices where top != .feelers || y > 4 {
            for x in rows[y].indices where rows[y][x] {
                let isAtAnEnd = Self.isEmpty(rows, x, y - 1) != Self.isEmpty(rows, x, y + 1)
                let isAtASide = Self.isEmpty(rows, x - 1, y) != Self.isEmpty(rows, x + 1, y)
                if isAtAnEnd, isAtASide { softer[y][x] = false }
            }
        }
        return softer
    }

    /// Light falls from above.
    private func lit(_ rows: [[Bool]]) -> [[Ink?]] {
        rows.indices.map { y in
            rows[y].indices.map { x in
                guard rows[y][x] else { return nil }
                return Self.isEmpty(rows, x, y - 1) ? .light : Self.isEmpty(rows, x, y + 1) ? .shade : .body
            }
        }
    }

    private static func isEmpty(_ rows: [[Bool]], _ x: Int, _ y: Int) -> Bool {
        !rows.indices.contains(y) || !rows[y].indices.contains(x) || !rows[y][x]
    }

    private func shadeEars(_ drawn: inout [[Ink?]]) {
        let inside: [(Int, Int)] =
            switch top {
            case .ears: [(1, 3), (2, 3), (1, 4), (2, 4)]
            case .horns: [(1, 4)]
            default: []
            }
        for (x, y) in inside { (drawn[y][x], drawn[y][Self.side - 1 - x]) = (.shade, .shade) }
    }

    /// What stands up at its right is one pixel lower.
    private func twitch(_ drawn: inout [[Ink?]]) {
        for x in Self.side - 5..<Self.side {
            for y in (1...3).reversed() { drawn[y][x] = drawn[y - 1][x] }
        }
    }

    private func drawEyes(_ moment: Moment, into drawn: inout [[Ink?]]) {
        for left in [4, 10] {
            if moment == .shut {
                for x in left..<left + 2 { drawn[9][x] = .dark }
                continue
            }
            let x = left + (moment == .left ? -1 : moment == .right ? 1 : 0)
            for y in 7...9 { (drawn[y][x], drawn[y][x + 1]) = (.dark, .dark) }
            drawn[7][x] = .glint
        }
    }
}
