import Testing

@testable import ForgeDemo
@testable import ForgeLink
@testable import ForgeStore

/// What the app shows before the factory, and when a pairing is the one it
/// goes by (docs/spec-ios.md §5.1, §5.16, §9.1).
@MainActor
@Suite(.timeLimit(.minutes(1))) struct EntryTests {
    private let keeper = FakeKeeper()
    private let entry: Entry
    private let link = FakeLink()
    private let nextLink = FakeLink()

    init() {
        entry = Entry(keeper, clock: .demo())
        let (first, next) = (kept("studio-mac", 1, link), kept("laptop", 4, nextLink))
        keeper.hand.withLock { ($0.mac, $0.next) = (first, next) }
    }

    private func kept(_ name: String, _ number: Int, _ link: FakeLink) -> KeptMac {
        KeptMac(name: name, number: number, link: link)
    }

    private func set(_ change: @Sendable (inout FakeKeeper.Hand) -> Void) {
        keeper.hand.withLock { change(&$0) }
    }

    private func start() async {
        entry.cameToFront()
        await entry.settled()
    }

    private func until(_ isSo: () -> Bool) async throws {
        for _ in 0..<2_000 where !isSo() { try await Task.sleep(for: .milliseconds(1)) }
        try #require(isSo(), "it never came")
    }

    private var stage: String {
        switch entry.stage {
        case .reading: "reading"
        case .closed: "closed"
        case .unreadable: "unreadable"
        case .unpaired: "unpaired"
        case .paired(let paired): paired.mac
        }
    }

    // MARK: The start

    /// The phone may be locked until then.
    @Test func theKeysAreReadOnceTheAppIsInFront() async {
        entry.wentToBack()
        #expect(stage == "reading" && keeper.asked == [])
        entry.cameToFront()
        entry.cameToFront()
        await entry.settled()
        #expect(stage == "studio-mac" && keeper.asked == ["current"])
        #expect(link.connects == 1, "it connects at once")
        await start()
        #expect(keeper.asked == ["current"], "a phone that's paired isn't read again")
    }

    @Test func aPhoneWithoutAPairingIsWelcomed() async {
        set { $0.mac = nil }
        await start()
        #expect(stage == "unpaired" && entry.paired == nil)
    }

    /// Neither is a phone that isn't paired.
    @Test func keysThatArentReadAreNoPairingThatIsGone() async {
        set { $0.end = .closed }
        await start()
        #expect(stage == "closed")
        await start()
        #expect(keeper.asked == ["current", "current"], "it tries by itself in front")
        set { $0.end = nil }
        entry.readAgain()
        await entry.settled()
        #expect(stage == "studio-mac")
    }

    @Test func aPairingItCantReadIsSaidAndNotReadAgain() async {
        set { $0.end = .unreadable }
        await start()
        await start()
        #expect(stage == "unreadable" && keeper.asked == ["current"])
        entry.pair(with: "FORGE1:x")
        await entry.settled()
        #expect(stage == "laptop" && nextLink.connects == 1)
    }

    // MARK: Pairing

    @Test func aPairingShowsItsDigitsAndThenTheMac() async throws {
        set { ($0.mac, $0.waits, $0.saysYesTooLate) = (nil, true, true) }
        await start()
        entry.pair(with: "FORGE1:x")
        #expect(entry.pairing == .connecting)
        try await until { entry.pairing == .digits("482913") }
        #expect(stage == "unpaired")
        // The Mac's yes counts even as you leave: it's kept.
        entry.cancel()
        await entry.settled()
        #expect(stage == "laptop" && entry.paired?.number == 4)
        #expect(entry.pairing == nil && entry.ended == nil && !entry.isLeaving)
        #expect(nextLink.connects == 1, "at once, or the Mac forgets it")
    }

    nonisolated static let ends: [PairingEnd] = [
        .badCode, .refused, .notConfirmed, .said("no"), .ranOut, .wrongMac,
        .update(.mac, words: "old"), .update(.app, words: "old"), .relayAway("relay.example"),
        .offline, .tooMany, .noAnswer, .unreadable, .faceIDOff, .notKept,
    ]

    /// Every way it's refused, from Welcome and from a phone that's paired.
    @Test(arguments: ends) func aPairingThatFailsChangesNothingAndSaysWhy(end: PairingEnd) async {
        for isPaired in [true, false] {
            let link = FakeLink()
            let mac = isPaired ? kept("studio-mac", 1, link) : nil
            let keeper = FakeKeeper()
            keeper.hand.withLock { ($0.mac, $0.pairingEnd) = (mac, end) }
            let entry = Entry(keeper, clock: .demo())
            entry.cameToFront()
            await entry.settled()
            entry.pair(with: "FORGE1:x")
            await entry.settled()
            #expect(entry.ended == end && entry.pairing == nil)
            #expect(entry.paired?.mac == (isPaired ? "studio-mac" : nil))
            #expect(link.closes == 0, "the Mac before is still its Mac")
            #expect(keeper.asked == ["current", "pair FORGE1:x"])
            // The two that have a screen of their own.
            let isScreen = switch end {
            case .wrongMac, .update: true
            default: false
            }
            #expect((end.words == nil) == isScreen)
            entry.goBack()
            #expect(entry.ended == nil)
        }
    }

    @Test func cancellingSaysNothingAndLeavingTheAppDoes() async throws {
        set { $0.waits = true }
        await start()
        for isCancelled in [true, false] {
            entry.pair(with: "FORGE1:x")
            try await until { entry.pairing == .digits("482913") }
            if isCancelled { entry.cancel() } else { entry.wentToBack() }
            #expect(entry.isLeaving && entry.pairing != nil, "until its keys are gone")
            // The first reason holds.
            if isCancelled { entry.wentToBack() } else { entry.cancel() }
            await entry.settled()
            #expect(entry.ended == (isCancelled ? nil : .left))
            #expect(stage == "studio-mac" && entry.pairing == nil && !entry.isLeaving)
        }
    }

    @Test func onePairingAtATimeAndTheNextClearsTheLastOnesWords() async throws {
        set { ($0.mac, $0.pairingEnd) = (nil, .refused) }
        await start()
        entry.pair(with: "FORGE1:x")
        await entry.settled()
        #expect(entry.ended == .refused)
        set { $0.waits = true }
        entry.pair(with: "FORGE1:x")
        #expect(entry.ended == nil)
        entry.pair(with: "FORGE1:y")
        entry.cancel()
        await entry.settled()
        #expect(keeper.asked == ["current", "pair FORGE1:x", "pair FORGE1:x"])
    }

    @Test func aNewMacTakesTheOldOnesPlace() async throws {
        await start()
        let old = try #require(entry.paired?.session)
        entry.pair(with: "FORGE1:x")
        await entry.settled()
        #expect(stage == "laptop" && entry.paired?.session !== old)
        #expect(link.closes == 1 && link.connects == 1 && nextLink.connects == 1)
    }

    // MARK: Not let in

    @Test(arguments: [
        (Why.notLetIn, Stop.Kind.notLetIn), (.wrongMac, .wrongMac),
        (.update(.app, words: "old"), .update(.app, words: "old")),
    ])
    func aMacThatStopsItCoversTheFactoryUntilItsLetIn(why: Why, kind: Stop.Kind) async throws {
        await start()
        let session = try #require(entry.paired?.session)
        link.open()
        try await until { session.isOpen }
        #expect(session.stop == nil)
        link.lose(why)
        try await until { session.stop?.kind == kind }
        #expect(session.stop?.isTrying == false && session.reach == nil)

        // A try that doesn't get so far shows nothing of the factory either.
        for (why, reach) in [(Why.macAway, Reach.Kind.macAway), (.offline, .offline)] {
            entry.tryAgain()
            try await until { session.stop?.isTrying == true }
            #expect(session.stop?.reach == nil)
            let connects = link.connects
            entry.tryAgain()
            #expect(link.connects == connects, "once at a time")
            link.lose(why)
            try await until { session.stop?.isTrying == false }
            #expect(session.stop?.kind == kind && session.stop?.reach?.kind == reach)
        }
        entry.tryAgain()
        link.open()
        try await until { session.stop == nil && session.isOpen }
    }

    @Test func aMacThatsOnlyAwayStopsNothing() async throws {
        for why in [Why.macAway, .relayAway, .offline, .tooMany, .left, .unknown] {
            #expect(Stop(why) == nil && !why.stops)
        }
        for why in [Why.notLetIn, .wrongMac, .update(.mac, words: "old")] {
            #expect(Stop(why) != nil && why.stops, "the link and the screens agree")
        }
    }

    // MARK: Leaving and coming back

    @Test func theAppIsOnlyConnectedInFront() async throws {
        await start()
        let session = try #require(entry.paired?.session)
        link.open()
        try await until { session.isOpen }
        // Control Center comes and goes.
        entry.cameToFront()
        #expect(link.connects == 1)
        entry.wentToBack()
        try await until { !session.isOpen }
        #expect(link.closes == 1 && session.stop == nil)
        entry.cameToFront()
        #expect(link.connects == 2 && keeper.asked == ["current"])
    }

    /// The keys take a moment, and the app may be gone by then.
    @Test func anAppThatIsLeftWhileItReadsItsKeysConnectsWhenItsBack() async throws {
        entry.cameToFront()
        entry.wentToBack()
        await entry.settled()
        #expect(stage == "studio-mac" && link.connects == 0)
        entry.cameToFront()
        #expect(link.connects == 1)
    }

    /// The Mac forgets a phone that it doesn't see again at once.
    @Test func aPhonePairedAsYouLeaveStillConnects() async throws {
        set { ($0.mac, $0.waits, $0.saysYesTooLate) = (nil, true, true) }
        await start()
        entry.pair(with: "FORGE1:x")
        try await until { entry.pairing == .digits("482913") }
        entry.wentToBack()
        await entry.settled()
        #expect(stage == "laptop" && nextLink.connects == 1 && nextLink.closes == 0)
        // Once the Mac has seen it, it's closed like any other.
        let session = try #require(entry.paired?.session)
        nextLink.open()
        try await until { nextLink.closes == 1 }
        #expect(!session.isOpen && nextLink.asked() == [])
        entry.cameToFront()
        #expect(nextLink.connects == 2)
        nextLink.open()
        try await until { session.isOpen }
        entry.wentToBack()
        #expect(nextLink.closes == 2)
    }

    /// Leaving a moment later, before its first connection opens, doesn't
    /// end that either. Nor is it closed if you're back by then.
    @Test func aPhoneJustPairedKeepsItsFirstConnectionAsYouLeave() async throws {
        set { $0.mac = nil }
        await start()
        entry.pair(with: "FORGE1:x")
        await entry.settled()
        let session = try #require(entry.paired?.session)
        entry.wentToBack()
        #expect(nextLink.connects == 1 && nextLink.closes == 0)
        entry.cameToFront()
        nextLink.open()
        try await until { session.isOpen }
        #expect(nextLink.closes == 0)
    }

    /// A stop ends its being new: a try you make after one is closed as you
    /// leave.
    @Test(arguments: [Why.notLetIn, .wrongMac, .update(.app, words: "old")])
    func aPhoneJustPairedThatIsRefusedIsClosedLikeAnyOther(why: Why) async throws {
        set { $0.mac = nil }
        await start()
        entry.pair(with: "FORGE1:x")
        await entry.settled()
        let session = try #require(entry.paired?.session)
        nextLink.lose(why)
        try await until { session.stop?.isTrying == false }
        #expect(nextLink.closes == 0, "you're there to read it")
        entry.tryAgain()
        try await until { session.stop?.isTrying == true }
        entry.wentToBack()
        #expect(nextLink.connects == 2 && nextLink.closes == 1)
    }

    /// Refused while you're gone, it's closed there and then.
    @Test func aPhoneJustPairedThatIsRefusedWhileYouAreGoneIsClosed() async throws {
        set { $0.mac = nil }
        await start()
        entry.pair(with: "FORGE1:x")
        await entry.settled()
        let session = try #require(entry.paired?.session)
        entry.wentToBack()
        #expect(nextLink.closes == 0)
        nextLink.lose(.notLetIn)
        try await until { nextLink.closes == 1 }
        entry.cameToFront()
        #expect(session.stop?.kind == .notLetIn && nextLink.connects == 1, "it still says so")
    }

    /// The Mac has forgotten it by then, so nothing is left to wait for.
    @Test func aPhoneJustPairedStopsTryingOnceItsTimeIsOver() async throws {
        let world = World(newFor: .milliseconds(50))
        world.session.start()
        world.session.leave()
        #expect(world.link.connects == 1 && world.link.closes == 0)
        world.link.lose(.macAway)
        try await world.until { world.link.closes == 1 }
        world.session.comeBack()
        #expect(world.link.connects == 2)
    }

    @Test func aPhoneWhoseTimeIsOverInFrontIsClosedAsYouLeave() async throws {
        let world = World(newFor: .milliseconds(50))
        world.session.start()
        world.link.lose(.macAway)
        try await world.until { !world.session.isNew }
        #expect(world.link.closes == 0, "it goes on trying while you're there")
        world.session.leave()
        #expect(world.link.closes == 1)
    }

    /// Nor does what the last try said go.
    @Test func aStopIsStillOneWhenTheAppComesBack() async throws {
        await start()
        let session = try #require(entry.paired?.session)
        link.lose(.notLetIn)
        try await until { session.stop != nil }
        entry.tryAgain()
        try await until { session.stop?.isTrying == true }
        link.lose(.tooMany)
        try await until { session.stop?.isTrying == false }
        let stop = try #require(session.stop)
        // Nothing is tried by itself here, so no time is promised.
        #expect(stop.reach?.words(in: entry.clock.calendar) == "Wait a minute, then try again.")
        entry.wentToBack()
        entry.cameToFront()
        await session.settled()
        try await Task.sleep(for: .milliseconds(30))
        #expect(session.stop == stop && link.connects == 2)

        // A try that you leave is over, and says nothing.
        entry.tryAgain()
        try await until { session.stop?.isTrying == true }
        entry.wentToBack()
        try await until { session.stop?.isTrying == false }
        #expect(session.stop?.kind == .notLetIn && session.stop?.reach == nil)
    }

    @Test func forgettingDeletesThePairingOrSaysItCouldnt() async throws {
        await start()
        set { $0.refusesToForget = true }
        await entry.forget()
        #expect(entry.couldntForget && stage == "studio-mac" && link.closes == 0)
        set { $0.refusesToForget = false }
        await entry.forget()
        #expect(!entry.couldntForget && stage == "unpaired" && link.closes == 1)
        await entry.forget()
        #expect(keeper.asked == ["current", "forget", "forget"])
    }

    /// A pairing begun meanwhile would lose its keys.
    @Test func whileItForgetsNothingElseIsAsked() async throws {
        set { $0.holdsForgetting = true }
        await start()
        let forgetting = Task { await entry.forget() }
        try await until { keeper.asked == ["current", "forget"] }
        entry.pair(with: "FORGE1:x")
        #expect(entry.pairing == nil)
        let again = Task { await entry.forget() }
        try await Task.sleep(for: .milliseconds(50))
        #expect(keeper.asked == ["current", "forget"])
        set { $0.holdsForgetting = false }
        await forgetting.value
        await again.value
        await entry.settled()
        #expect(stage == "unpaired" && keeper.asked == ["current", "forget"])
        entry.pair(with: "FORGE1:x")
        #expect(entry.pairing == .connecting, "and then it pairs again")
        await entry.settled()
    }

    /// Neither the keys it goes by nor what ends it are touched.
    @Test func whileItPairsNothingElseIsAsked() async throws {
        set { $0.waits = true }
        await start()
        entry.pair(with: "FORGE1:x")
        try await until { entry.pairing == .digits("482913") }
        await entry.forget()
        entry.readAgain()
        try await Task.sleep(for: .milliseconds(50))
        #expect(keeper.asked == ["current", "pair FORGE1:x"])
        #expect(stage == "studio-mac" && link.closes == 0)
        entry.cancel()
        try await until { entry.pairing == nil }
        #expect(stage == "studio-mac" && entry.ended == nil)
    }

    // MARK: The field

    @Test func aTextIsRefusedOnceYouAreDoneWithIt() {
        let wrong = "That isn't a Forge pairing code."
        let problem = { (draft: CodeDraft) in draft.problem(keeper.reading(of: draft.text)) }
        var draft = CodeDraft()
        draft.putAway()
        #expect(problem(draft) == nil, "nothing is wrong with nothing")
        draft.paste("forge phone pair")
        #expect(problem(draft) == wrong)
        #expect(!draft.write("forge phone pai") && problem(draft) == nil)
        draft.putAway()
        #expect(problem(draft) == wrong)
        draft.paste("FORGE2:x")
        #expect(problem(draft) == "This code is from a newer Forge. Update the app.")
        draft.paste("FORGE1:x")
        #expect(draft.text == "FORGE1:x" && problem(draft) == nil)
        #expect(draft.write("FORGE1:x\n") && draft.text == "FORGE1:x", "Return adds nothing")
    }
}
