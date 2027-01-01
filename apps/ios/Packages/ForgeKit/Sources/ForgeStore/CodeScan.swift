import ForgeLink

/// What comes of the codes the camera has in view (docs/spec-ios.md §5.1).
/// Each may be a secret: it's held in memory only, and goes with this.
public struct CodeScan: Hashable, Sendable {
    public typealias Instant = ContinuousClock.Instant

    /// How long a code is out of view before it's gone: the camera loses one
    /// for a moment now and then.
    static let gone = Duration.seconds(1)
    /// How long a wrong code is in view before it's said.
    static let patience = Duration.seconds(2)
    /// How long the camera may take to see what's before it.
    static let warmUp = Duration.seconds(3)

    private struct Sighting: Hashable {
        let first: Instant
        var last: Instant
    }

    /// The code of the pairing that just failed, which may still be in view.
    private var tried: String?
    private var triedLast: Instant?
    private var wrong: Sighting?
    private var newer: Sighting?
    private var isTaken = false
    /// What's wrong with what's in view.
    public private(set) var problem: String?

    public init(tried: String? = nil) { self.tried = tried.map(Self.bare) }

    /// The camera begins to look, also again. Nothing was seen meanwhile, so
    /// nothing counts as gone.
    public mutating func start(at now: Instant) {
        triedLast = now + Self.warmUp
        (wrong, newer, problem) = (nil, nil, nil)
    }

    /// Everything that's in view now. Gives the code to pair with, once.
    public mutating func look(
        at texts: [String], _ now: Instant, reading: (String) -> CodeReading
    ) -> String? {
        guard !isTaken else { return nil }
        if let tried {
            if texts.contains(where: { Self.bare($0) == tried }) {
                triedLast = now
            } else if let triedLast, triedLast.duration(to: now) >= Self.gone {
                self.tried = nil
            }
        }
        let read = texts.filter { Self.bare($0) != tried }.map { (text: $0, is: reading($0)) }
        if let code = read.first(where: { $0.is == .code }) {
            (isTaken, problem) = (true, nil)
            return code.text
        }
        Self.follow(&newer, isInView: read.contains { $0.is == .newer }, now)
        Self.follow(&wrong, isInView: read.contains { $0.is == .none }, now)
        if newer != nil {
            problem = CodeReading.newer.problem
        } else if let wrong, wrong.first.duration(to: wrong.last) >= Self.patience {
            problem = CodeReading.none.problem
        } else {
            problem = nil
        }
        return nil
    }

    private static func follow(_ sighting: inout Sighting?, isInView: Bool, _ now: Instant) {
        if isInView {
            sighting = Sighting(first: sighting?.first ?? now, last: now)
        } else if let last = sighting?.last, last.duration(to: now) >= gone {
            sighting = nil
        }
    }

    /// A pasted code may have white space in it, which isn't the code's.
    private static func bare(_ text: String) -> String { text.filter { !$0.isWhitespace } }
}

extension CodeReading {
    /// What's said of a text that can't be paired with.
    var problem: String? {
        switch self {
        case .code: nil
        case .newer: "This code is from a newer version of Pixelbots. Update the app."
        case .none: "That isn't a Pixelbots pairing code."
        }
    }
}
