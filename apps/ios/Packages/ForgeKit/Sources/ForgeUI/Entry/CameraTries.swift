/// Starts the scanner's camera, and does so again by itself for a while
/// before it's said that it can't (docs/spec-ios.md §5.1).
struct CameraTries: Equatable {
    typealias Instant = ContinuousClock.Instant

    /// How long it tries before that's said.
    static let patience = Duration.seconds(3)
    /// From one try to the next.
    static let pause = Duration.milliseconds(500)

    private(set) var camera: Camera
    /// Which try is under way or came through. Each has a scanner of its own.
    private(set) var attempt: Int?
    private var tries = 0
    /// Since when it has been trying, later by the time it was on.
    private var began: Instant
    private var next: Instant
    private var onSince: Instant?
    /// Whether it stopped once, and had its time again for that.
    private var hasStopped = false

    init(_ access: CameraAccess, at now: Instant) {
        camera = .starting
        (began, next) = (now, now)
        look(access, at: now)
    }

    /// Looked at again and again, while the scanner is in front.
    mutating func look(_ access: CameraAccess, at now: Instant) {
        switch access {
        case .notAsked: stand(.asking)
        case .refused: stand(.refused)
        case .none: stand(.missing)
        case .away, .ready:
            switch camera {
            case .asking, .refused, .missing:
                camera = .starting
                begin(at: now)
            case .starting, .retrying, .on, .failed: break
            }
            guard camera == .starting || camera == .retrying else { return }
            if began.duration(to: now) >= Self.patience {
                stand(.failed)
            } else if access == .ready, attempt == nil, now >= next {
                tries += 1
                attempt = tries
            }
        }
    }

    /// The scanner is in front again. The time it wasn't doesn't count.
    mutating func comeBack(at now: Instant) {
        begin(at: now)
        if camera == .failed { camera = .retrying }
    }

    /// You ask for it.
    mutating func tryAgain(at now: Instant) {
        if camera == .failed { comeBack(at: now) }
    }

    mutating func started(_ attempt: Int, at now: Instant) {
        guard attempt == self.attempt, camera != .on else { return }
        (camera, onSince) = (.on, now)
    }

    /// It didn't start, or it stopped.
    mutating func failed(_ attempt: Int, at now: Instant) {
        guard attempt == self.attempt else { return }
        if let onSince { stopped(after: onSince.duration(to: now), at: now) }
        if camera == .on { camera = .starting }
        (self.attempt, onSince, next) = (nil, nil, now + Self.pause)
    }

    /// The first time, and after a good while, it has all its time again.
    /// One that comes and goes only has what's left, or it would never end.
    private mutating func stopped(after wasOn: Duration, at now: Instant) {
        began = hasStopped && wasOn < Self.patience ? began + wasOn : now
        hasStopped = true
    }

    private mutating func begin(at now: Instant) {
        (began, next, hasStopped) = (now, now, false)
    }

    private mutating func stand(_ camera: Camera) {
        (self.camera, attempt, onSince) = (camera, nil, nil)
    }
}
