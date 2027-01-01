import AskSamples
import Testing
@testable import ForgeUI

@MainActor struct QuestionsTests {
    @Test func oldestFirstAndNavigationStaysOnTheQuestionBeingRead() {
        let questions = Questions()
        let first = QuestionID.ask(1), second = QuestionID.ask(2), third = QuestionID.run(3)
        questions.update([first, second], isWriting: false)
        #expect(questions.shown == first)
        questions.move(1)
        questions.update([first, second, third], isWriting: false)
        #expect(questions.shown == second)
        #expect(questions.position == "2 of 3")
        questions.update([first, third], isWriting: false)
        #expect(questions.shown == third)
    }

    @Test func arrivingNeverTakesAWritersPromptEvenWhenTheyStopTyping() {
        let questions = Questions()
        questions.update([.ask(1)], isWriting: true)
        #expect(questions.shown == nil)
        questions.update([.ask(1)], isWriting: false)
        #expect(questions.shown == nil)
        questions.open(.ask(1))
        #expect(questions.shown == .ask(1))
    }

    @Test func laterLastsForTheSessionAndNewQuestionsDoNotUndoIt() {
        let questions = Questions()
        questions.update([.ask(1)], isWriting: false)
        questions.later()
        questions.update([.ask(1), .ask(2)], isWriting: false)
        #expect(questions.shown == nil)
        questions.open(.ask(2))
        #expect(questions.shown == .ask(2))
    }

    @Test func anExplicitLinkCanArriveBeforeTheAskList() {
        let questions = Questions()
        questions.open(.ask(2))
        questions.update([], isWriting: false)
        questions.update([.ask(1), .ask(2)], isWriting: true)
        #expect(questions.shown == .ask(2))
    }

    @Test func acknowledgmentsKeepTheirPlaceAndAreNeverRecordedTwice() {
        let questions = Questions()
        questions.record("You said yes", ask: 7, after: "earlier", doneCard: 83)
        questions.record("You said yes", ask: 7, after: "later")
        #expect(questions.receipts.count == 1)
        #expect(questions.receipts.first?.after == "earlier")
        #expect(questions.receipts.first?.doneCard == 83)
    }

    @Test func readingProofIsOfTheWholeExactAskAndOnlyAfterItsRest() throws {
        let ask = try Asks.info(try #require(Asks.all["command"]?.first))
        var reading = QuestionReading()
        #expect(!reading.allows(ask))
        reading.begin(ask)
        reading.sawEnd(of: ask)
        #expect(!reading.allows(ask))
        reading.rested(ask)
        #expect(reading.allows(ask))
        reading.needsNewEnd(of: ask)
        #expect(!reading.allows(ask))
        reading.sawEnd(of: ask)
        #expect(reading.allows(ask))
        var changed = ask
        changed.requestedBy = "another bot"
        #expect(!reading.allows(changed))
        reading.begin(changed)
        reading.rested(changed)
        #expect(!reading.allows(changed))
        reading.sawEnd(of: ask)
        #expect(!reading.allows(changed))
        reading.sawEnd(of: changed)
        #expect(reading.allows(changed))
    }
}
