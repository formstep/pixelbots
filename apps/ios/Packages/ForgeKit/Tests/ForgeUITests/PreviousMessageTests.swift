import ForgeWire
import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI

@MainActor struct PreviousMessageTests {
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

    @Test func aPendingLandingCannotAdvanceASecondTap() async throws {
        let demo = try await Demo(link: HistoryLink(total: 20, yours: [5, 10]))
        await demo.store.loadChat(.lead)
        let previous = PreviousMessage()
        previous.sees(["m5", "m10", "m20"], yours: ["m5", "m10"], first: "m20", startsAbove: false)
        previous.find(in: demo.store, talk: .lead)
        #expect(previous.destination == "m10")
        #expect(previous.landed == nil)
        #expect(previous.isBusy)
        previous.find(in: demo.store, talk: .lead)
        #expect(previous.destination == "m10")
        previous.lands(on: "m10")
        #expect(!previous.isBusy)
        previous.find(in: demo.store, talk: .lead)
        #expect(previous.destination == "m5")
    }

    @Test func aSearchSkipsBotOnlyPagesAndLandsOnTheNearestYours() async throws {
        let link = HistoryLink(total: 300, yours: [174, 177])
        let demo = try await Demo(link: link)
        let chat = demo.store.chat(.lead)
        await demo.store.loadChat(.lead)
        let previous = PreviousMessage()
        previous.find(in: demo.store, talk: .lead)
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
        previous.find(in: demo.store, talk: .lead)
        previous.find(in: demo.store, talk: .lead)
        await previous.settled()
        #expect(previous.state == .more(250))
        #expect(link.older.count == 5, "a second tap while looking does nothing")
        previous.find(in: demo.store, talk: .lead)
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
        previous.find(in: demo.store, talk: .lead)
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
        previous.find(in: demo.store, talk: .lead)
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
        previous.find(in: demo.store, talk: .lead)
        await previous.settled()
        #expect(previous.state == .failed("the factory is being loaded again; try in a moment"))
        #expect(demo.store.chat(.lead).problem == nil, "search failure belongs to its recovery lane")
        #expect(previous.destination == nil)
        link.fail(before: nil, words: nil)
        previous.find(in: demo.store, talk: .lead)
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
        previous.find(in: demo.store, talk: .lead)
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

    @Test func onlyTheCurrentDescriptionByYouIsATarget() async throws {
        let link = HistoryLink(total: 80, yours: [])
        let demo = try await Demo(link: link)
        await demo.store.loadChat(.lead)
        let previous = PreviousMessage()
        previous.sees([PreviousMessage.description, "m80"], yours: [PreviousMessage.description],
                      first: "m80", startsAbove: false)
        previous.find(in: demo.store, talk: .lead)
        await previous.settled()
        #expect(previous.destination == PreviousMessage.description)
        #expect(!demo.store.chat(.lead).hasOlder, "unread pages may contain a nearer message")
        previous.cancel()
        previous.sees([PreviousMessage.description, "m80"], yours: [], first: "m80", startsAbove: false)
        previous.find(in: demo.store, talk: .lead)
        await previous.settled()
        #expect(previous.destination == nil, "creating the card is not authorship of its current description")
    }
}
