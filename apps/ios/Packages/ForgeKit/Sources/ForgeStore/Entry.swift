import ForgeLink
import Observation

/// What stands before the factory: the keys are read, the phone is paired,
/// or it's paired again (docs/spec-ios.md §5.1, §5.16, §9.1).
@MainActor @Observable
public final class Entry {
    public enum Stage {
        /// The Keychain is being read.
        case reading
        /// iOS didn't open it.
        case closed
        /// A pairing is there that this app can't read.
        case unreadable
        case unpaired
        case paired(Paired)
    }

    public struct Paired {
        /// The Mac's name, and this phone's number on it.
        public var mac: String
        public var number: Int
        public var session: Session
    }

    /// A pairing that's under way.
    public enum Pairing: Hashable {
        case connecting
        /// To compare with the Mac's.
        case digits(String)
    }

    private enum Leaving {
        case cancelled, leftApp
    }

    public private(set) var stage = Stage.reading
    public private(set) var pairing: Pairing?
    /// How the last pairing failed, until the next one begins.
    public private(set) var ended: PairingEnd?
    /// Whether the keys couldn't be deleted when you forgot the Mac.
    public private(set) var couldntForget = false
    /// Whether the keys are being read, also again.
    public private(set) var isReading = false
    private var leaving: Leaving?
    /// A pairing begun meanwhile would lose its keys.
    private var isForgetting = false
    @ObservationIgnored private var isInFront = false

    public let clock: WallClock
    @ObservationIgnored private let keeper: any MacKeeper
    @ObservationIgnored private var work: Task<Void, Never>?

    public init(_ keeper: any MacKeeper, clock: WallClock) {
        (self.keeper, self.clock) = (keeper, clock)
    }

    /// Whether the pairing is being stopped, which takes a moment.
    public var isLeaving: Bool { leaving != nil }

    public var paired: Paired? {
        if case .paired(let paired) = stage { paired } else { nil }
    }

    public func reading(of text: String) -> CodeReading { keeper.reading(of: text) }

    // MARK: The app

    /// The app is in front, so the phone is unlocked. Keys that weren't read
    /// yet are.
    public func cameToFront() {
        let wasAway = !isInFront
        isInFront = true
        switch stage {
        case .reading, .closed: readAgain()
        case .paired(let paired): if wasAway { paired.session.comeBack() }
        case .unreadable, .unpaired: break
        }
    }

    /// Not while it pairs: Cancel would then stop the reading instead.
    public func readAgain() {
        guard pairing == nil, !isReading else { return }
        isReading = true
        work = Task { await read() }
    }

    /// The app isn't in front any more. Neither a pairing nor a connection
    /// outlives that.
    public func wentToBack() {
        isInFront = false
        leave(.leftApp)
        paired?.session.leave()
    }

    /// `isNew` is whether the phone was paired just now.
    private func read(isNew: Bool = false) async {
        isReading = true
        defer { isReading = false }
        do {
            guard let mac = try await keeper.current() else {
                stage = .unpaired
                return
            }
            // Not when a screen comes: a phone just paired must be back at
            // its Mac within 30 seconds, even if you left meanwhile.
            let session = Session(link: mac.link, clock: clock, isNew: isNew)
            if !isInFront { session.leave() }
            session.start()
            stage = .paired(Paired(mac: mac.name, number: mac.number, session: session))
        } catch {
            stage = error == .unreadable ? .unreadable : .closed
        }
    }

    // MARK: Pairing

    public func pair(with text: String) {
        guard pairing == nil, !isForgetting else { return }
        clearFailures()
        pairing = .connecting
        work = Task {
            await finish(pairing: text)
            (pairing, leaving) = (nil, nil)
        }
    }

    private func finish(pairing text: String) async {
        do {
            try await keeper.pair(with: text) { [weak self] in await self?.show($0) }
        } catch {
            // Whoever cancels knows why it ended.
            if leaving != .cancelled { ended = error }
            return
        }
        // It's kept, even if you left just then, and the one before isn't.
        paired?.session.end()
        await read(isNew: true)
    }

    public func cancel() { leave(.cancelled) }

    /// Back to where the pairing began, from a screen that said how it ended.
    public func goBack() { ended = nil }

    private func show(_ digits: String) {
        if pairing != nil, leaving == nil { pairing = .digits(digits) }
    }

    private func leave(_ why: Leaving) {
        guard pairing != nil, leaving == nil else { return }
        leaving = why
        work?.cancel()
    }

    /// One failure stands on a screen, until the next thing is tried.
    private func clearFailures() {
        (ended, couldntForget) = (nil, false)
        paired?.session.clearStopsReach()
    }

    // MARK: A Mac that doesn't let it in

    /// Connects once more.
    public func tryAgain() {
        clearFailures()
        paired?.session.tryAgain()
    }

    public func forget() async {
        guard pairing == nil, !isForgetting, let paired else { return }
        clearFailures()
        isForgetting = true
        defer { isForgetting = false }
        do {
            try await keeper.forget()
        } catch {
            couldntForget = true
            return
        }
        paired.session.end()
        stage = .unpaired
    }

    /// Waits until what's going on is done.
    func settled() async { await work?.value }
}

extension PairingEnd {
    /// What's said of it over the buttons, a command between backticks. None
    /// where a screen of its own says it.
    public var words: String? {
        switch self {
        case .badCode: "That code is used up or wrong. Run `forge phone pair` again."
        case .refused: "Pairing was refused on your Mac."
        case .notConfirmed: "Nobody confirmed on your Mac in time."
        case .said(let words): words
        case .ranOut:
            "The code ran out, or your Mac went away. Run `forge phone pair` again."
        case .relayAway(let relay): "The relay at `\(relay)` isn't answering."
        case .offline: "This phone is offline. Connect it, then paste the code again."
        case .tooMany:
            "The relay had too many tries. Wait a minute, then run `forge phone pair` again."
        case .noAnswer: "Your Mac didn't answer. Run `forge phone pair` again."
        case .unreadable:
            "This app can't read what your Mac answered. Run `forge phone pair` again."
        case .faceIDOff:
            "Face ID is off for Forge on this phone. Turn it on in Settings, then paste the code again."
        case .notKept: "This phone couldn't save the pairing. Run `forge phone pair` again."
        case .left:
            "Pairing stopped because you left the app. Run `forge phone pair` again."
        case .wrongMac, .update: nil
        }
    }
}
