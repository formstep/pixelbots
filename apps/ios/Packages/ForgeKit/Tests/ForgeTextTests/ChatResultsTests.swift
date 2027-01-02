import Foundation
import Testing
@testable import ForgeText
@testable import ForgeWire

@Suite struct ChatResultsTests {
    func result(_ card: Int, at: Int = 20, done: Int? = 50, project: String = "shop") -> ResultInfo {
        ResultInfo(card: card, title: "Work", project: project, bot: "developer", run: 1,
                   words: "You can refund an item.", tried: [], tainted: false, atMs: at, doneAtMs: done, pictures: [])
    }
    @Test func replacesTheDurableAnswerAndUsesAcceptanceTime() {
        let receipt = MessageInfo(seq: 8, id: "yes", author: "forge", authorKind: .known(.forge),
                                  text: "You said #83 is done", tsMs: 50, approval: ApprovalNotice(answers: .init(id: 2)))
        let feed = ChatResults(results: [result(83)], done: [83], messages: [receipt])
        #expect(feed.groups["yes"]?.results.map(\.card) == [83])
        #expect(feed.inserted.isEmpty)
        #expect(feed.groups["yes"]?.atMs == 50)
    }
    @Test func unfinishedAndMissingCardsNeverMakeBubbles() {
        let feed = ChatResults(results: [result(1), result(2)], done: [], messages: [])
        #expect(feed.groups.isEmpty)
    }
    @Test func olderFactoriesUsePublicationTimeOnlyAfterDoneIsKnown() {
        let feed = ChatResults(results: [result(83, done: nil)], done: [83], messages: [])
        #expect(feed.inserted.first?.tsMs == 20)
    }
    @Test func proseAndAnotherCardsNumberNeverReplaceAnAnswer() {
        let bot = MessageInfo(id: "bot", author: "developer", authorKind: .known(.bot), text: "#83 is done", tsMs: 50)
        let other = MessageInfo(id: "other", author: "forge", authorKind: .known(.forge), text: "#830 is done", tsMs: 50,
                                approval: ApprovalNotice(answers: .init(id: 2)))
        let feed = ChatResults(results: [result(83)], done: [83], messages: [bot, other])
        #expect(feed.groups["bot"] == nil)
        #expect(feed.groups["other"] == nil)
        #expect(feed.inserted.count == 1)
    }
    @Test(arguments: ["You answered developer: \"#83 is done\"", "You said #83 is not done.", "You said #830 is done.", "You allowed card #83."])
    func unrelatedAnswersAreNeverReplaced(_ words: String) {
        let message = MessageInfo(id: "other", author: "forge", authorKind: .known(.forge), text: words,
                                  tsMs: 50, approval: ApprovalNotice(answers: .init(id: 2)))
        let feed = ChatResults(results: [result(83)], done: [83], messages: [message])
        #expect(feed.groups["other"] == nil)
        #expect(feed.removed.isEmpty)
        #expect(feed.inserted.count == 1)
    }

    @Test func threeTogetherThenTheProjectNotAGlobalShelf() {
        let feed = ChatResults(results: (1...7).map { result($0) }, done: Set(1...7), messages: [])
        let group = feed.groups.values.first
        #expect(feed.groups.count == 1)
        #expect(group?.results.count == 3)
        #expect(group?.more == 4)
        #expect(group?.project == "shop")
    }
    @Test func anotherProjectOrARealMessageBreaksAGroup() {
        let message = MessageInfo(id: "between", author: "you", authorKind: .known(.you), text: "And this?", tsMs: 55)
        let feed = ChatResults(results: [result(1), result(2, done: 60), result(3, done: 60, project: "other")], done: [1, 2, 3], messages: [message])
        #expect(feed.groups.count == 3)
    }
    @Test func resultsBeforeTheLoadedHistoryWaitForPaging() {
        let feed = ChatResults(results: [result(83)], done: [83], messages: [], notBefore: 100)
        #expect(feed.groups.isEmpty)
    }

    @Test func resultsRespectStreamPositionsEvenWhenTimestampsGoBackwards() {
        let messages = [
            MessageInfo(seq: 1, id: "a", author: "you", authorKind: .known(.you), text: "Hello", tsMs: 10),
            MessageInfo(seq: 2, id: "b", author: "you", authorKind: .known(.you), text: "Hello", tsMs: 20),
            MessageInfo(seq: 3, id: "c", author: "lead", authorKind: .known(.bot), text: "Hello", tsMs: 50)
        ]
        let words = ChatWords(messages, writing: [("draft", "run")],
                              spots: ["draft": Spot(after: 1, place: 1), "c": Spot(after: 1, place: 2)])
        let feed = ChatResults(
            results: [result(1, done: 10), result(2, done: 30), result(3, done: 50)],
            done: [1, 2, 3], messages: messages)
        let lines = chatLines(words.showing(feed), runs: [], waiting: [], foldsRuns: false,
                              at: Moment(Date(timeIntervalSince1970: 0), calendar: .current))
        #expect(lines.dropFirst().map(\.id) == ["a", "draft", "result 1", "result 2", "c", "b", "result 3"])
    }
}
