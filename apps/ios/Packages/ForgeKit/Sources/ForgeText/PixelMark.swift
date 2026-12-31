/// The marks of a state that the apps draw themselves, in pixels as a bot's
/// face is. Onur chose them on 2026-12-31. A pixel is a whole point, so they're
/// as sharp on a screen with one pixel a point as on one with three.
public enum PixelMark: Hashable, Sendable, CaseIterable {
    /// Something is worked on: five tiles and a gap. A tile slides into it,
    /// then the next.
    case tiles
    /// It failed: a block broken in two.
    case crack
    /// It waits for you: an empty field with its cursor, where you go on.
    case field
    /// It warns.
    case warning

    public struct Box: Hashable, Sendable {
        public let x, y, wide, high: Int
    }

    /// How wide the widest is.
    public static let across = 13
    /// Into how many steps a tile's slide falls, and how many there are until
    /// the tiles stand as they did.
    public static let slide = 4
    public static let steps = way.count * slide

    public var wide: Int { boxes().map { $0.x + $0.wide }.max() ?? 0 }
    public var high: Int { boxes().map { $0.y + $0.high }.max() ?? 0 }

    /// What's drawn of it. What isn't is left open, for whatever it stands
    /// on. Only the tiles have more than one step.
    public func boxes(at step: Int = 0) -> [Box] {
        switch self {
        case .tiles: Self.tiles(at: step)
        case .crack:
            Self.boxes([
                ".#####..####.", "#####..######", "#####..######", "######..#####", "#######..####",
                "######..#####", "#####..######", "#####..######", ".###..######.",
            ])
        case .field:
            Self.boxes([
                ".###########.", "#...........#", "#..##.......#", "#..##.......#", "#..##.......#",
                "#..##.......#", "#..##.......#", "#...........#", ".###########.",
            ])
        case .warning: Self.boxes(["##", "##", "##", "##", "##", "##", "..", "##", "##"])
        }
    }

    /// The way of the gap through three columns and two rows. It's an eight,
    /// so that nothing goes round.
    private static let way = [(0, 0), (1, 0), (1, 1), (2, 1), (2, 0), (1, 0), (1, 1), (0, 1)]
    private static let tile = 3

    private static func tiles(at step: Int) -> [Box] {
        let (move, gone) = (step / slide % way.count, step % slide)
        let (gap, next) = (way[move], way[(move + 1) % way.count])
        return (0..<2).flatMap { y in (0..<3).map { x in (x, y) } }.filter { $0 != gap }.map { x, y in
            // The one that slides goes to where the gap is.
            let far = (x, y) == next ? gone : 0
            return Box(
                x: x * slide + (gap.0 - next.0) * far, y: y * slide + (gap.1 - next.1) * far,
                wide: tile, high: tile)
        }
    }

    private static func boxes(_ rows: [String]) -> [Box] {
        rows.enumerated().flatMap { y, row in
            row.enumerated().filter { $0.element == "#" }.map { Box(x: $0.offset, y: y, wide: 1, high: 1) }
        }
    }
}
