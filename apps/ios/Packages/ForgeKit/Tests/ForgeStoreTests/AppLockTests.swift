import Foundation
import Synchronization
import Testing

@testable import ForgeDemo
@testable import ForgeLink
@testable import ForgeStore

/// The phone's owner in a test's hands.
private final class FakeOwner: OwnerCheck {
    struct Hand {
        var hasPasscode = true
        var says = true
        /// Whether Face ID is still looking.
        var waits = false
        var asked = 0
    }
    let hand = Mutex(Hand())

    var asked: Int { hand.withLock(\.asked) }
    func set(_ change: @Sendable (inout Hand) -> Void) { hand.withLock { change(&$0) } }

    func canTell() -> Bool { hand.withLock(\.hasPasscode) }

    func isOwner() async -> Bool {
        hand.withLock { $0.asked += 1 }
        while hand.withLock(\.waits), !Task.isCancelled {
            try? await Task.sleep(for: .milliseconds(2))
        }
        return hand.withLock(\.says)
    }
}

/// The app lock and the cover (docs/spec-ios.md §5.15).
@MainActor
@Suite(.timeLimit(.minutes(1))) final class AppLockTests {
    private let owner = FakeOwner()
    private let keeper = FakeKeeper()
    private let link = FakeLink()
    private let nextLink = FakeLink()
    private let defaults: UserDefaults
    private let suite = "forge-lock-\(UUID().uuidString)"
    /// Since the phone was started, sleep included.
    private var uptime: Duration = .seconds(5_000)

    init() throws {
        defaults = try #require(UserDefaults(suiteName: suite))
        let (mac, next) = (
            KeptMac(name: "studio-mac", number: 1, link: link),
            KeptMac(name: "laptop", number: 4, link: nextLink)
        )
        keeper.hand.withLock { ($0.mac, $0.next) = (mac, next) }
    }

    deinit { UserDefaults.standard.removePersistentDomain(forName: suite) }

    private func lock() -> AppLock {
        AppLock(owner, defaults: defaults) { [unowned self] in uptime }
    }

    /// The app is started, and in front.
    private func start(_ lock: AppLock? = nil) async -> Entry {
        let entry = Entry(keeper, clock: .demo(), lock: lock ?? self.lock())
        entry.cameToFront()
        await entry.settled()
        return entry
    }

    private func away(_ entry: Entry, for seconds: Int) async {
        entry.wentToBack()
        uptime += .seconds(seconds)
        entry.cameToFront()
        await entry.settled()
    }

    private func until(_ isSo: () -> Bool) async throws {
        for _ in 0..<2_000 where !isSo() { try await Task.sleep(for: .milliseconds(1)) }
        try #require(isSo(), "it never came")
    }

    // MARK: When it asks

    @Test func aStartAsksAndConnectsOnlyOnceItsYou() async throws {
        owner.set { $0.waits = true }
        let entry = Entry(keeper, clock: .demo(), lock: lock())
        #expect(entry.isCovered, "from the first moment")
        entry.cameToFront()
        try await until { owner.asked == 1 }
        #expect(entry.isLocked && entry.isCovered)
        #expect(link.connects == 0)
        owner.set { $0.waits = false }
        await entry.settled()
        #expect(!entry.isLocked && !entry.isCovered && link.connects == 1)
    }

    /// Nobody is let in by a no, nor by a second one.
    @Test func aNoLeavesItLockedUntilYouAskAgain() async {
        owner.set { $0.says = false }
        let entry = await start()
        for asked in 1...3 {
            #expect(entry.isLocked && entry.isCovered && owner.asked == asked)
            #expect(link.connects == 0, "nothing is read behind it")
            entry.unlock()
            await entry.settled()
        }
        // The prompt went, and the app is active again: it doesn't ask by itself.
        entry.becameInactive()
        entry.cameToFront()
        await entry.settled()
        #expect(entry.isLocked && owner.asked == 4)
        owner.set { $0.says = true }
        entry.unlock()
        await entry.settled()
        #expect(!entry.isLocked && link.connects == 1)
    }

    @Test func itAsksAgainAfterMoreThanAMinute() async {
        let entry = await start()
        await away(entry, for: 60)
        #expect(owner.asked == 1 && !entry.isLocked && link.connects == 2)
        owner.set { $0.says = false }
        await away(entry, for: 61)
        #expect(owner.asked == 2 && entry.isLocked)
        #expect(link.connects == 2, "it isn't connected while it's locked")
        // Leaving and coming back at once doesn't open it.
        await away(entry, for: 1)
        #expect(owner.asked == 3 && entry.isLocked)
        owner.set { $0.says = true }
        await away(entry, for: 1)
        #expect(!entry.isLocked && link.connects == 3)
    }

    /// Its prompt makes the app inactive, which isn't leaving it.
    @Test func faceIDsOwnPromptIsNoLeaving() async throws {
        owner.set { $0.waits = true }
        let entry = Entry(keeper, clock: .demo(), lock: lock())
        entry.cameToFront()
        try await until { owner.asked == 1 }
        entry.becameInactive()
        entry.unlock()
        owner.set { $0.waits = false }
        await entry.settled()
        #expect(!entry.isLocked && entry.isCovered, "until it's active again")
        entry.cameToFront()
        #expect(!entry.isCovered && owner.asked == 1 && link.connects == 1)
    }

    /// A yes that comes once you've left opens nothing: it may be somebody
    /// else who comes back.
    @Test func aYesAfterYouLeftOpensNothing() async throws {
        owner.set { $0.waits = true }
        let entry = Entry(keeper, clock: .demo(), lock: lock())
        entry.cameToFront()
        try await until { owner.asked == 1 }
        entry.wentToBack()
        owner.set { $0.waits = false }
        try await Task.sleep(for: .milliseconds(50))
        #expect(entry.isLocked && link.connects == 0)
        entry.unlock()
        await entry.settled()
        #expect(entry.isLocked && owner.asked == 1, "nobody is asked while it's away")
    }

    // MARK: What it holds back

    @Test func whileItsLockedNothingElseIsDone() async {
        owner.set { $0.says = false }
        let entry = await start()
        entry.pair(with: "FORGE1:x")
        #expect(entry.pairing == nil)
        await entry.forget()
        entry.tryAgain()
        await entry.settled()
        #expect(keeper.asked == ["current"] && link.connects == 0)
        #expect(entry.paired?.mac == "studio-mac")
    }

    @Test func aPhoneThatIsntPairedHasNothingToLock() async {
        keeper.hand.withLock { $0.mac = nil }
        let entry = await start()
        #expect(!entry.isLocked && !entry.isCovered && owner.asked == 0)
        // Whoever pairs it is its owner.
        entry.pair(with: "FORGE1:x")
        await entry.settled()
        #expect(!entry.isLocked && owner.asked == 0 && nextLink.connects == 1)
        await away(entry, for: 61)
        #expect(owner.asked == 1)
    }

    // MARK: The cover

    /// iOS keeps a picture of the app for its switcher.
    @Test func theCoverStandsWheneverTheAppIsntActive() async {
        let entry = await start()
        #expect(!entry.isCovered)
        entry.becameInactive()
        #expect(entry.isCovered && !entry.isLocked, "under Control Center too")
        entry.cameToFront()
        #expect(!entry.isCovered && link.connects == 1 && owner.asked == 1)
        entry.wentToBack()
        #expect(entry.isCovered)
        // Also with the lock turned off.
        entry.cameToFront()
        entry.lock?.isOn = false
        entry.becameInactive()
        #expect(entry.isCovered)
    }

    @Test func theMacAppHasNeither() async {
        let entry = Entry(keeper, clock: .demo())
        #expect(!entry.isCovered)
        entry.cameToFront()
        await entry.settled()
        entry.becameInactive()
        #expect(!entry.isCovered && !entry.isLocked && link.connects == 1)
    }

    // MARK: The switch

    @Test func turnedOffItAsksNoMoreAndStaysOff() async {
        let entry = await start()
        entry.lock?.isOn = false
        await away(entry, for: 3_600)
        #expect(owner.asked == 1 && !entry.isLocked)
        let next = lock()
        #expect(!next.isOn && next.canLock)
        #expect(await !start(next).isLocked)
        // Turned on it doesn't throw you out.
        next.isOn = true
        #expect(next.isOn && !next.isLocked)
        #expect(lock().isOn && lock().isLocked)
    }

    @Test func withoutAPasscodeItsOffAndCantBeTurnedOn() async {
        owner.set { $0.hasPasscode = false }
        let lock = lock()
        #expect(!lock.canLock && !lock.isOn && !lock.isLocked)
        lock.isOn = true
        #expect(!lock.isOn && defaults.object(forKey: "lock.isOn") == nil)
        let entry = await start(lock)
        #expect(owner.asked == 0 && link.connects == 1)
        // Once there's one it's on, as it was from the start.
        owner.set { $0.hasPasscode = true }
        await away(entry, for: 61)
        #expect(lock.canLock && lock.isOn && owner.asked == 1)
    }
}
