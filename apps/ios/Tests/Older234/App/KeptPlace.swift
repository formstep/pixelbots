import CoreGraphics

/// Whether what was in view when a page came keeps its place: at rest where
/// it stood, and under a finger at most one look behind it and `slack` off,
/// until the finger leaves it there.
struct KeptPlace {
    /// Still, dragged by a finger, or running on after the finger left.
    enum Motion { case still, dragged, runsOn }

    /// The chat at one frame.
    struct Look {
        var places: [String: CGFloat] = [:]
        /// How far the finger has dragged, or had when it left.
        var finger: CGFloat = 0
        var motion = Motion.still
    }

    /// What the chat did when the messages changed. One that runs on may get
    /// no page, and one that's dragged only as that begins.
    let came: Motion
    /// How far anything was from where it may be, to within `slack` under a finger.
    private(set) var most: CGFloat = 0
    /// Nothing was left of what was in view.
    private(set) var isLost = false
    private(set) var isOver = false
    /// "‹read moved>/‹finger>" for each look that differs from the one before.
    private(set) var story: [String] = []
    private let read: [String: CGFloat]
    private let start: CGFloat
    private var finger: CGFloat = 0
    private var looks = 0
    private var hasDragged: Bool
    private var hasLeft = false
    /// How many looks a page gets that no finger drags.
    private static let atRest = 4
    /// The pan takes up to some 8 points for itself before the chat goes along,
    /// so all that's read may stay that far from the finger until it leaves.
    private static let slack: CGFloat = 10

    init(after before: Look, came: Motion) {
        self.came = came
        read = before.places
        start = before.motion == .dragged ? before.finger : 0
        hasDragged = came == .dragged
    }

    mutating func sees(_ now: Look) {
        guard !isOver else { return }
        looks += 1
        let before = finger
        if now.motion == .dragged { hasDragged = true }
        if hasDragged { finger = now.finger - start }
        let moves = read.compactMap { id, y in now.places[id].map { $0 - y } }
        tells(moves)
        // The first is asked in the middle of its layout: where the day stood
        // on top, everything is said to be some 100 points higher. That's
        // never drawn. A film of the Simulator, with a mark in it for each of
        // these frames, has every message in its place from the first on.
        guard looks > 1 else { return }
        // Then it goes on from the finger, and nothing says how far it should.
        if now.motion == .runsOn {
            story.append("runs on")
            isOver = true
            return
        }
        // One look after the finger left, nothing may be behind it any more.
        let from = hasLeft ? finger : before
        let (low, high) = (min(from, finger), max(from, finger))
        if moves.isEmpty { isLost = true }
        let slack = hasDragged ? Self.slack : 0
        most = moves.reduce(most) { max($0, low - $1 - slack, $1 - high - slack) }
        isOver = hasDragged ? hasLeft : looks >= Self.atRest
        hasLeft = hasDragged && now.motion != .dragged
    }

    private mutating func tells(_ moves: [CGFloat]) {
        let worst = moves.max { abs($0 - finger) < abs($1 - finger) }
        let words = (worst.map { "\(Int($0.rounded()))" } ?? "gone") + "/\(Int(finger.rounded()))"
        if story.last != words { story.append(words) }
    }
}
