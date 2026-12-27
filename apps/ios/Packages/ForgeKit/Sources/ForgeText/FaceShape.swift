/// The twelve shapes a bot's face has, in the Mac's order. Their names are
/// for the code: no screen says one.
public enum FaceShape: CaseIterable, Sendable {
    case robot, hound, mouse, cat, block, squid, bear, fox, chick, dome, bug, beetle

    /// The rows over the eyes, and the one under them.
    private var outline: (top: String, feet: String) {
        switch self {
        case .robot: ("......../XXXXXXXX", "XX....XX")
        case .hound: ("X......X/XX....XX", "XX....XX")
        case .mouse: ("XX....XX/XX....XX", ".X....X.")
        case .cat: ("X......X/XX....XX", ".XXXXXX.")
        case .block: ("......../XXXXXXXX", ".XXXXXX.")
        case .squid: ("..XXXX../.XXXXXX.", "X......X")
        case .bear: ("XX....XX/XX....XX", "XXXXXXXX")
        case .fox: ("XX....XX/XX....XX", "...XX...")
        case .chick: ("..XXXX../.XXXXXX.", ".X....X.")
        case .dome: ("..XXXX../.XXXXXX.", "XXXXXXXX")
        case .bug: (".X....X./.X....X.", ".XXXXXX.")
        case .beetle: (".X....X./.X....X.", "XX....XX")
        }
    }

    public func pixels(_ eyes: Eyes = .open) -> Pixels {
        let row = eyes.row
        return Pixels("\(outline.top)/XXXXXXXX/\(row)/\(row)/XXXXXXXX/\(outline.feet)")
    }
}

/// A face's eyes, which are holes in it.
public enum Eyes: Sendable {
    case open, leftClosed, rightClosed

    fileprivate var row: String {
        switch self {
        case .open: "XX.XX.XX"
        case .leftClosed: "XXXXX.XX"
        case .rightClosed: "XX.XXXXX"
        }
    }
}

/// Eight by seven square pixels, by row, `true` where one is drawn.
public struct Pixels: Hashable, Sendable {
    public static let width = 8
    public static let height = 7

    public let rows: [[Bool]]

    fileprivate init(_ rows: String) {
        self.rows = rows.split(separator: "/").map { $0.map { $0 == "X" } }
    }
}
