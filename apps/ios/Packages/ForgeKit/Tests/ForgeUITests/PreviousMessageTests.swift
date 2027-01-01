import ForgeWire
import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI

extension PreviousMessage {
    fileprivate func sees(_ rows: [String], yours: Set<String>, first: String, startsAbove: Bool) {
        laysOut(ChatOrder(rows: rows, yours: yours))
        sees(VisibleRow(id: first, startsAbove: startsAbove))
    }
}

@MainActor struct PreviousMessageTests {
    @Test func scrollingAwayFromALandingByAnyMeansEndsTheJump() {
        let previous = PreviousMessage()
        previous.sees(["first", "bot", "second"], yours: ["first", "second"], first: "second", startsAbove: true)
        previous.lands(on: "second")
        previous.sees(VisibleRow(id: "second"))
        #expect(previous.landed == "second" && previous.ownsPaging)
        previous.sees(VisibleRow(id: "bot", startsAbove: true))
        #expect(previous.landed == nil && !previous.ownsPaging)
        #expect(previous.candidate == "first")
    }

    @Test func theLaneStaysUntilYouAreBackAtTheEnd() {
        let previous = PreviousMessage()
        previous.keepsLane(browses: false, hasOlder: true)
        #expect(!previous.hasLane)
        previous.keepsLane(browses: true, hasOlder: false)
        #expect(!previous.hasLane, "nothing of yours is above")
        previous.keepsLane(browses: true, hasOlder: true)
        previous.keepsLane(browses: true, hasOlder: false)
        #expect(previous.hasLane)
        previous.keepsLane(browses: false, hasOlder: true)
        #expect(!previous.hasLane)
    }

    @Test func aSearchWaitsForThePageThatIsAlreadyRead() async throws {
        let link = HistoryLink(total: 200, yours: [120])
        let demo = try await Demo(link: link)
        await demo.store.loadChat(.lead)
        link.hold()
        let paging = Task { await demo.store.readOlder(in: .lead, once: {}) }
        try await until { link.isHolding }
        let previous = PreviousMessage()
        previous.find(in: demo.store, talk: .lead, once: {})
        link.release()
        await previous.settled()
        #expect(await paging.value == .read(50))
        #expect(link.older.map(\.before) == [151])
        #expect(previous.destination == "m120")
    }

    @Test func pagingGoesOnAfterASearchThatWasGivenUp() async throws {
        let link = HistoryLink(total: 200, yours: [])
        let demo = try await Demo(link: link)
        await demo.store.loadChat(.lead)
        link.hold()
        let previous = PreviousMessage()
        previous.find(in: demo.store, talk: .lead, once: {})
        try await until { link.isHolding }
        previous.cancel()
        let paging = Task { await demo.store.readOlder(in: .lead, once: {}) }
        await Task.yield()
        link.release()
        #expect(await paging.value == .read(50))
        #expect(link.older.map(\.before) == [151, 151])
        #expect(demo.store.chat(.lead).messages.first?.seq == 101)
    }

    @Test func onlyYourMessagesAboveTheViewportCount() {
        let previous = PreviousMessage()
        previous.sees(["first", "bot", "second", "forge", "third"], yours: ["first", "second", "third"],
                      first: "second", startsAbove: false)
        #expect(previous.candidate == "first")
        previous.sees(["first", "bot", "second", "forge", "third"], yours: ["first", "second", "third"],
                      first: "second", startsAbove: true)
        #expect(previous.candidate == "second", "a partially visible message starts above the viewport")
        previous.lands(on: "second")
        #expect(previous.candidate == "first", "a second jump must not repeat the landed message")
        previous.cancel()
        #expect(previous.candidate == "second", "manual scrolling uses the viewport again")
    }

    @Test func earlierMessagesAreReindexedAfterPrependingAndRemovingPages() {
        let previous = PreviousMessage()
        previous.sees(["bot", "last"], yours: ["last"], first: "bot", startsAbove: true)
        #expect(previous.candidate == nil)
        previous.laysOut(ChatOrder(rows: ["old", "bot", "last"], yours: ["old", "last"]))
        #expect(previous.candidate == "old")
        previous.sees(VisibleRow(id: "last", startsAbove: true))
        #expect(previous.candidate == "last")
        previous.laysOut(ChatOrder(rows: ["bot"]))
        #expect(previous.candidate == nil)
    }

    @Test func aPendingLandingCannotAdvanceASecondTap() async throws {
        let demo = try await Demo(link: HistoryLink(total: 20, yours: [5, 10]))
        await demo.store.loadChat(.lead)
        let previous = PreviousMessage()
        previous.sees(["m5", "m10", "m20"], yours: ["m5", "m10"], first: "m20", startsAbove: false)
        previous.find(in: demo.store, talk: .lead, once: {})
        #expect(previous.destination == "m10")
        #expect(previous.landed == nil)
        #expect(previous.isBusy)
        previous.find(in: demo.store, talk: .lead, once: {})
        #expect(previous.destination == "m10")
        previous.lands(on: "m10")
        #expect(!previous.isBusy)
        previous.find(in: demo.store, talk: .lead, once: {})
        #expect(previous.destination == "m5")
    }

    @Test func aSearchSkipsBotOnlyPagesAndLandsOnTheNearestYours() async throws {
        let link = HistoryLink(total: 300, yours: [174, 177])
        let demo = try await Demo(link: link)
        let chat = demo.store.chat(.lead)
        await demo.store.loadChat(.lead)
        let previous = PreviousMessage()
        previous.find(in: demo.store, talk: .lead, once: {})
        await previous.settled()
        #expect(previous.destination == "m177")
        #expect(chat.messages.first?.seq == 151)
        #expect(link.older.map(\.before) == [251, 201])
        #expect(previous.state == .idle)
    }

    @Test func oneTapIsBoundedAndTheNextContinues() async throws {
        let link = HistoryLink(total: 600, yours: [299])
        let demo = try await Demo(link: link)
        await demo.store.loadChat(.lead)
        let previous = PreviousMessage()
        previous.find(in: demo.store, talk: .lead, once: {})
        previous.find(in: demo.store, talk: .lead, once: {})
        await previous.settled()
        #expect(previous.state == .more(250))
        #expect(link.older.count == 5, "a second tap while looking does nothing")
        previous.find(in: demo.store, talk: .lead, once: {})
        await previous.settled()
        #expect(previous.destination == "m299")
        #expect(link.older.last?.before == 301)
    }

    @Test func anOversizedPageIsHalvedAndItsRealCountIsUsed() async throws {
        let link = HistoryLink(total: 600, yours: [], largest: 12)
        let demo = try await Demo(link: link)
        // Initial reads retain their existing contract; seed the newest page
        // so this test isolates the older-page search and its retry limits.
        demo.store.chat(.lead).take(newest: try link.newest(50), limit: 50)
        let previous = PreviousMessage()
        previous.find(in: demo.store, talk: .lead, once: {})
        await previous.settled()
        #expect(previous.state == .more(60))
        #expect(link.older.count == 15)
        #expect(Array(link.older.prefix(3)).map(\.limit) == [50, 25, 12])
        #expect(Set(link.older.prefix(3).compactMap(\.before)) == [551])
    }

    @Test func theBeginningIsKnownOnlyAfterHistoryEnds() async throws {
        let link = HistoryLink(total: 80, yours: [])
        let demo = try await Demo(link: link)
        await demo.store.loadChat(.lead)
        let previous = PreviousMessage()
        previous.find(in: demo.store, talk: .lead, once: {})
        await previous.settled()
        #expect(previous.state == .none)
        #expect(previous.destination == nil)
        #expect(!demo.store.chat(.lead).hasOlder)
    }

    @Test func aFailureKeepsItsWordsAndRetryStartsAtTheLastGoodPage() async throws {
        let link = HistoryLink(total: 300, yours: [177])
        let demo = try await Demo(link: link)
        await demo.store.loadChat(.lead)
        link.fail(before: 201, words: "the factory is being loaded again; try in a moment")
        let previous = PreviousMessage()
        previous.find(in: demo.store, talk: .lead, once: {})
        await previous.settled()
        #expect(previous.state == .failed("the factory is being loaded again; try in a moment"))
        #expect(demo.store.chat(.lead).problem == nil, "search failure belongs to its recovery lane")
        #expect(previous.destination == nil)
        link.fail(before: nil, words: nil)
        previous.find(in: demo.store, talk: .lead, once: {})
        await previous.settled()
        #expect(previous.destination == "m177")
        #expect(link.older.map(\.before) == [251, 201, 201])
    }

    @Test func cancellationIgnoresALatePageAndNeverLands() async throws {
        let link = HistoryLink(total: 200, yours: [149])
        let demo = try await Demo(link: link)
        await demo.store.loadChat(.lead)
        link.hold()
        let previous = PreviousMessage()
        previous.find(in: demo.store, talk: .lead, once: {})
        try await until { link.isHolding }
        previous.cancel()
        link.release()
        await previous.settled()
        // The call deliberately ignores cancellation until released.
        try await until { !demo.store.chat(.lead).isReadingOlder }
        #expect(previous.destination == nil)
        #expect(previous.state == .idle)
        #expect(demo.store.chat(.lead).messages.first?.seq == 151)
    }

    /// The page is there and waits for the chat to be still. It's dropped,
    /// and whoever reads next, even before it's still, gets it anew.
    @Test func aFingerEndsASearchWhosePageWaits() async throws {
        let link = HistoryLink(total: 200, yours: [120])
        let demo = try await Demo(link: link)
        await demo.store.loadChat(.lead)
        let chat = demo.store.chat(.lead)
        let (scroll, previous) = (ChatScroll(), PreviousMessage())
        scroll.onTakeover = { previous.cancel() }
        let still = ScrollGeometry(
            contentOffset: CGPoint(x: 0, y: 200), contentSize: CGSize(width: 400, height: 1_200),
            contentInsets: EdgeInsets(), containerSize: CGSize(width: 400, height: 600))
        scroll.browse()
        scroll.moves(.decelerating, in: still, startsAtTop: false)
        var waits = false
        previous.find(in: demo.store, talk: .lead) {
            waits = true
            await scroll.awaitsOlder()
        }
        try await until { waits }
        scroll.moves(.interacting, in: still, startsAtTop: false)
        #expect(previous.state == .idle)
        let paging = Task { await demo.store.readOlder(in: .lead, once: scroll.awaitsOlder) }
        for _ in 0..<5 { await Task.yield() }
        #expect(chat.messages.first?.seq == 151)
        #expect(link.older.map(\.before) == [151], "the first is still waiting")
        scroll.moves(.idle, in: still, startsAtTop: false)
        #expect(await paging.value == .read(50))
        #expect(link.older.map(\.before) == [151, 151], "the first was dropped")
        #expect(chat.messages.first?.seq == 101)
        #expect(previous.destination == nil && previous.state == .idle)
    }

    @Test func onlyTheCurrentDescriptionByYouIsATarget() async throws {
        let link = HistoryLink(total: 80, yours: [])
        let demo = try await Demo(link: link)
        await demo.store.loadChat(.lead)
        let previous = PreviousMessage()
        previous.sees([PreviousMessage.description, "m80"], yours: [PreviousMessage.description],
                      first: "m80", startsAbove: false)
        previous.find(in: demo.store, talk: .lead, once: {})
        await previous.settled()
        #expect(previous.destination == PreviousMessage.description)
        #expect(!demo.store.chat(.lead).hasOlder, "unread pages may contain a nearer message")
        previous.cancel()
        previous.sees([PreviousMessage.description, "m80"], yours: [], first: "m80", startsAbove: false)
        previous.find(in: demo.store, talk: .lead, once: {})
        await previous.settled()
        #expect(previous.destination == nil, "creating the card is not authorship of its current description")
    }
}
