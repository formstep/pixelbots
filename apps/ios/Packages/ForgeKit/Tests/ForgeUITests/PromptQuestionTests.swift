import AppKit
import AskSamples
import ForgeDemo
import ForgeText
import ForgeWire
import Foundation
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct PromptQuestionTests {
    private func json(_ ask: String) -> String {
        """
        [{"id":3,"requested_by":"qa","channel":"#85","ask":\(ask),"created_at_ms":95460000}]
        """
    }

    private func stage(_ ask: String, setting: Setting = .dark) async throws -> (Stage, Demo, QuestionLink, Whereabouts) {
        let link = QuestionLink(json(ask))
        let demo = try await Demo(link: link)
        let whereabouts = Whereabouts()
        let stage = try await Stage(
            ChatScreen(session: demo.session, store: demo.store, talk: .lead)
                .environment(\.isDesk, true).environment(\.device, .here),
            of: demo.session, setting, whereabouts)
        try await Task.sleep(for: Desk.rest * 2)
        try await stage.settle()
        return (stage, demo, link, whereabouts)
    }

    private func button(_ name: String, in stage: Stage) async throws -> Stage.Heard {
        let heard = try await stage.heard()
        return try #require(heard.first { $0.role == "AXButton" && $0.label == name }, "Missing \(name): \(heard.map(\.label))")
    }

    @Test(arguments: ["button", "words"])
    func aSavedChatDraftDoesNotLockAnOpenedQuestion(_ answer: String) async throws {
        let ask = try #require(Asks.all["command"]?.first)
        let (stage, demo, link, whereabouts) = try await stage(ask)
        try await button("Later", in: stage).press()
        try await stage.settle()
        try await stage.write()
        let editor = try #require(stage.draftEditor)
        editor.insertText("keep my chat draft", replacementRange: NSRange(location: NSNotFound, length: 0))
        try await stage.settle()
        #expect(!demo.store.answerInteraction.allows(.button, to: 3))
        let count = demo.store.waiting
        try await button("\(count) \(count == 1 ? "question waits" : "questions wait")", in: stage).press()
        try await Task.sleep(for: Desk.rest * 2)
        try await stage.settle()
        #expect(demo.store.answerInteraction.allows(.button, to: 3))
        #expect(try await button("Allow once", in: stage).isOn)
        if answer == "words" {
            try await stage.write()
            let field = try #require(stage.draftEditor)
            field.insertText("answer in my own words", replacementRange: NSRange(location: NSNotFound, length: 0))
            try await stage.settle()
            #expect(try await button("Send", in: stage).isOn)
            try await button("Send", in: stage).press()
        } else {
            try await button("Allow once", in: stage).press()
        }
        try await until { whereabouts.questions(in: demo.store).receipts.count == 1 }
        try await stage.settle()
        #expect(link.answers.count == 1)
        #expect(demo.store.chat(.lead).draft == "keep my chat draft")
        #expect(try await stage.heard().contains { $0.role == "AXTextField" && $0.value == "keep my chat draft" })
    }

    @Test func anArrivingQuestionLeavesASavedDraftInSight() async throws {
        let ask = try #require(Asks.all["command"]?.first)
        let (stage, demo, link, _) = try await stage(ask)
        link.replace("[]")
        demo.store.retry([.asks])
        await demo.store.settled()
        demo.store.chat(.lead).draft = "keep my chat draft"
        try await stage.settle()
        link.replace(json(ask))
        demo.store.retry([.asks])
        await demo.store.settled()
        try await stage.settle()
        #expect(demo.store.asks.value?.isEmpty == false)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.role == "AXTextField" && $0.value == "keep my chat draft" })
        #expect(!heard.contains { $0.role == "AXButton" && $0.label == "Allow once" })
    }

    @Test func writingDisablesThisQuestionsButtonsAndAnotherMountedQuestionsButtons() async throws {
        let ask = try #require(Asks.all["command"]?.first)
        let (stage, demo, link, _) = try await stage(ask)
        link.replace(String(json(ask).dropLast()) + "," +
            "{\"id\":4,\"requested_by\":\"qa\",\"ask\":\(ask),\"created_at_ms\":95460001}]")
        demo.store.retry([.asks])
        await demo.store.settled()
        let other = try #require(demo.store.asks.value?.first { $0.id == 4 })
        let beside = try await Stage(DeskAnswers(info: other, store: demo.store), of: demo.session)
        try await Task.sleep(for: Desk.rest * 2)
        let here = try await button("Allow once", in: stage)
        let there = try await button("Allow once", in: beside)
        #expect(here.isOn && there.isOn)
        try stage.picture().keep("answer-ready")
        try await stage.write()
        let editor = try #require(stage.draftEditor)
        editor.insertText("keep these words", replacementRange: NSRange(location: NSNotFound, length: 0))
        try await stage.settle()
        try await beside.settle()
        #expect(try await !button("Allow once", in: stage).isOn)
        #expect(try await !button("Allow once", in: beside).isOn)
        try stage.picture().keep("answer-writing")
        here.press()
        there.press()
        try await stage.settle()
        #expect(link.answers.isEmpty)
        #expect(try await button("Send", in: stage).isOn)
        try await button("Send", in: stage).press()
        try await until { link.answers.count == 1 }
        #expect(link.answers.first?.contains("keep these words") == true)
    }

    @Test func thePhonesOwnWordsKeepEveryChoiceOffAndClearingBringsThemBack() async throws {
        let ask = try Asks.text(["kind": "question", "about": "which", "question": "Which?", "choices": ["Red", "Blue"]])
        let link = StagedLink(answers: [.approvalList: json(ask), .questionAnswer: "{}"], answerMeans: .unsigned)
        let demo = try await Demo(link: link)
        let info = try #require(demo.store.asks.value?.first)
        let page = AskPage(info, demo.store.place(of: info), demo.store.leader, demo.seen().moment)
        var giving = Giving(info, in: demo.store)
        giving.isInPrompt = true
        let stage = try await Stage(
            AskView(page: page, look: nil, talk: nil, isOn: true, giving: giving)
                .environment(\.device, .phone), of: demo.session)
        let choice = try await button("Red", in: stage)
        let cached = giving.give
        #expect(choice.isOn)
        try await stage.write()
        let editor = try #require(stage.draftEditor)
        editor.insertText("Green", replacementRange: NSRange(location: NSNotFound, length: 0))
        try await stage.settle()
        #expect(try await !button("Red", in: stage).isOn)
        #expect(try await button("Send", in: stage).isOn)
        choice.press()
        cached(.choice(1))
        try await stage.settle()
        #expect(!link.calls.contains(.questionAnswer))
        editor.selectAll(nil)
        editor.insertText("", replacementRange: editor.selectedRange())
        editor.window?.makeFirstResponder(nil)
        try await stage.settle()
        #expect(try await button("Red", in: stage).isOn)
        try await button("Red", in: stage).press()
        try await until { link.calls.filter { $0 == .questionAnswer }.count == 1 }
    }

    @Test func aWholePictureBlocksHeldAnswersAndEscapeRestoresTheQuestionAndDraft() async throws {
        let link = QuestionLink(json(Asks.done()))
        let demo = try await Demo(link: link)
        let setting = Setting(name: "window", screen: CGSize(width: 1_180, height: 900), foot: 0, head: 0)
        let stage = try await Stage(DeskView(session: demo.session, opening: "waiting:3"),
                                    of: demo.session, setting)
        try await Task.sleep(for: Desk.rest * 2)
        try await stage.scroll(listAt: 1)
        try await stage.settle()
        let yes = try await button("Yes, it's done", in: stage)
        #expect(yes.isOn)
        let after = try await button("After", in: stage)
        after.press()
        try await stage.settle()
        #expect(demo.store.answerInteraction.isEnlarged)
        #expect(try await !stage.heard().contains { $0.label == "Yes, it's done" })
        yes.press()
        try await stage.settle()
        #expect(link.answers.isEmpty)
        try stage.press(53)
        try await stage.settle()
        #expect(!demo.store.answerInteraction.isEnlarged)
        #expect(try await button("Yes, it's done", in: stage).isOn)
        try await stage.write()
        let editor = try #require(stage.draftEditor)
        editor.insertText("keep this draft", replacementRange: NSRange(location: NSNotFound, length: 0))
        try await stage.settle()
        let send = try await button("Send", in: stage)
        try await button("After", in: stage).press()
        try await stage.settle()
        send.press()
        try await stage.settle()
        #expect(link.answers.isEmpty)
        try stage.press(53)
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.role == "AXTextField" && $0.value == "keep this draft" })
        #expect(try await button("Send", in: stage).isOn)
        #expect(try await !button("Yes, it's done", in: stage).isOn)
        try await button("Send", in: stage).press()
        try await until { link.answers.count == 1 }
        #expect(link.answers.first?.contains("keep this draft") == true)
    }

    @Test func aQuestionIsNotHiddenWhenThereIsNobodyToWriteTo() async throws {
        let demo = try await Demo()
        let context = QuestionContext(store: demo.store, seen: demo.seen())
        let stage = try await Stage(
            Dock(hint: nil, writer: nil, room: 600, head: 0, hasSafeFoot: true, isRaised: .constant(false))
                .environment(\.isDesk, true).environment(\.questionContext, context),
            of: demo.session)
        try await Task.sleep(for: Desk.rest * 2)
        #expect(try await stage.heard().contains { $0.label == "Later" })
        #expect(try await stage.heard().contains { $0.label == "Allow once" })
    }

    @Test func aCachedControlRechecksReadProofAtDispatch() async throws {
        let link = QuestionLink(json(try #require(Asks.all["command"]?.first)))
        let demo = try await Demo(link: link)
        let info = try #require(demo.store.asks.value?.first)
        var accepts = true
        let stage = try await Stage(
            DeskAnswers(info: info, store: demo.store, accepts: { accepts }), of: demo.session)
        try await Task.sleep(for: Desk.rest * 2)
        let yes = try await button("Allow once", in: stage)
        accepts = false
        yes.press()
        try await stage.settle()
        #expect(link.answers.isEmpty)
    }

    @Test func anAnswerElsewhereRefusesEvenAStillMountedOldControl() async throws {
        let link = QuestionLink(json(try #require(Asks.all["command"]?.first)))
        let demo = try await Demo(link: link)
        let info = try #require(demo.store.asks.value?.first)
        let stage = try await Stage(DeskAnswers(info: info, store: demo.store), of: demo.session)
        try await Task.sleep(for: Desk.rest * 2)
        let yes = try await button("Allow once", in: stage)
        link.replace("[]")
        demo.store.retry([.asks])
        await demo.store.settled()
        yes.press()
        try await stage.settle()
        #expect(link.answers.isEmpty)
    }

    @Test func longChoicesStillLeaveTheirFieldReachableInAShort402WidePanel() async throws {
        let question = try Asks.text(["kind": "question", "about": "which", "question": "Which?",
            "choices": (1...4).map { "\($0) " + String(repeating: "Ｗ", count: 80) }])
        let setting = Setting(name: "short", screen: CGSize(width: 402, height: 600), foot: 0, head: 0)
        let (stage, _, _, _) = try await stage(question, setting: setting)
        try await stage.scroll(listAt: 1)
        try await stage.scroll(listAt: 2)
        let field = try #require(try await stage.heard().first { $0.role == "AXTextField" })
        #expect(field.frame.minY >= 0 && field.frame.maxY <= setting.screen.height)
        #expect(try await button("Later", in: stage).frame.minY >= 0)
    }

    @Test func theBotsReasonIsQuotedWithoutChangingTheCommandOrScope() async throws {
        let (stage, _, _, _) = try await stage(try #require(Asks.all["command"]?.first))
        let heard = try await stage.heard()
        for words in ["cargo test", "reason, “why”", "covers, this one call", "as, you, on your Mac"] {
            #expect(heard.contains { $0.label == words })
        }
    }

    @Test func laterRestoresThePromptAndItsCountReopensTheSameQuestion() async throws {
        let ask = try #require(Asks.all["command"]?.first)
        let (stage, demo, _, whereabouts) = try await stage(ask)
        #expect(whereabouts.questions(in: demo.store).shown == .ask(3))
        try await button("Later", in: stage).press()
        try await stage.settle()
        #expect(whereabouts.questions(in: demo.store).shown == nil)
        let count = demo.store.waiting
        try await button("\(count) \(count == 1 ? "question waits" : "questions wait")", in: stage).press()
        try await stage.settle()
        #expect(whereabouts.questions(in: demo.store).shown == .ask(3))
    }

    @Test func aLongPermissionCannotBeAnsweredBeforeItsEndWasSeen() async throws {
        let command = Array(repeating: "printf 'a long argument'", count: 120).joined(separator: " && ")
        let ask = Asks.permission("""
            {"kind":"command","line":"\(command)","asking":["printf"],"cwd":"/shop"}
            """)
        let (stage, _, link, _) = try await stage(ask)
        let yes = try await button("Allow once", in: stage)
        #expect(!yes.isOn)
        yes.press()
        #expect(link.answers.isEmpty)
        try await stage.scroll(listAt: 1)
        try await stage.settle()
        #expect(try await button("Allow once", in: stage).isOn)
        try await button("Deny", in: stage).press()
        try await until { link.answers.count == 1 }
    }

    @Test func awayAndARefreshedAskCannotUseOldReadProof() async throws {
        let ask = try #require(Asks.all["command"]?.first)
        let (stage, demo, link, _) = try await stage(ask)
        #expect(try await button("Allow once", in: stage).isOn)
        demo.store.isConnected = false
        try await stage.settle()
        try await button("Allow once", in: stage).press()
        #expect(link.answers.isEmpty)
        demo.store.isConnected = true
        link.replace(json(try #require(try Asks.withOneMore("command").last)))
        demo.store.ask(.asks)
        await demo.store.settled()
        try await stage.settle()
        #expect(try await !stage.heard().contains { $0.label == "Allow once" })
        #expect(link.answers.isEmpty)
    }

    @Test func refusalStaysInTheMacsWordsAndSuccessLeavesOneQuietLine() async throws {
        let ask = try #require(Asks.all["command"]?.first)
        let (stage, demo, link, whereabouts) = try await stage(ask)
        link.refuse("the ask changed on the Mac")
        try await button("Allow once", in: stage).press()
        try await until { link.answers.count == 1 }
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label == "the ask changed on the Mac" })
        #expect(whereabouts.questions(in: demo.store).receipts.isEmpty)
    }

    @Test func arrowsMoveOnlyWithAnEmptyFieldAndEscapeMeansLater() async throws {
        let (stage, demo, link, whereabouts) = try await stage(try #require(Asks.all["command"]?.first))
        let first = json(try #require(Asks.all["command"]?.first))
        let second = """
            {"id":4,"requested_by":"qa","ask":\(try #require(Asks.all["budget"]?.first)),"created_at_ms":95460001}
            """
        link.replace(String(first.dropLast()) + "," + second + "]")
        demo.store.ask(.asks)
        await demo.store.settled()
        try await stage.write()
        let editor = try #require(stage.draftEditor)
        editor.insertText("keep this", replacementRange: NSRange(location: NSNotFound, length: 0))
        try await stage.settle()
        try stage.press(124)
        #expect(whereabouts.questions(in: demo.store).shown == .ask(3))
        editor.selectAll(nil)
        editor.insertText("", replacementRange: editor.selectedRange())
        try await stage.settle()
        try stage.press(124)
        #expect(whereabouts.questions(in: demo.store).shown == .ask(4))
        try stage.press(53)
        #expect(whereabouts.questions(in: demo.store).shown == nil)
        #expect(link.answers.isEmpty)
    }

    @Test func returnNeverAnswersAPermissionEvenWithWordsInItsField() async throws {
        let (stage, _, link, _) = try await stage(try #require(Asks.all["command"]?.first))
        try stage.press(36, [], "\r")
        try await stage.write()
        let editor = try #require(stage.draftEditor)
        editor.insertText("do something else", replacementRange: NSRange(location: NSNotFound, length: 0))
        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try await stage.settle()
        #expect(link.answers.isEmpty)
    }

    @Test func wordsPastTheLimitAndADoubleClickSendNothingExtra() async throws {
        let (stage, _, link, _) = try await stage(try #require(Asks.all["command"]?.first))
        try await stage.write()
        try #require(stage.draftEditor).insertText(String(repeating: "x", count: 4_001),
            replacementRange: NSRange(location: NSNotFound, length: 0))
        try await stage.settle()
        try await button("Send", in: stage).press()
        try await stage.settle()
        #expect(link.answers.isEmpty)
        #expect(try await !button("Allow once", in: stage).isOn)
        let editor = try #require(stage.draftEditor)
        editor.selectAll(nil)
        editor.insertText("", replacementRange: editor.selectedRange())
        try await stage.settle()
        link.hold(true)
        let yes = try await button("Allow once", in: stage)
        yes.press()
        try await until { link.answers.count == 1 }
        yes.press()
        try await stage.settle()
        #expect(link.answers.count == 1)
        link.hold(false)
    }

    @Test func yourAnswerLeavesExactlyOneQuietLine() async throws {
        let (stage, demo, link, whereabouts) = try await stage(try #require(Asks.all["command"]?.first))
        try await button("Allow once", in: stage).press()
        try await until { whereabouts.questions(in: demo.store).receipts.count == 1 }
        try await stage.settle()
        #expect(link.answers.count == 1)
        #expect(try await stage.heard().count { $0.label == "You answered qa: Allow once" } == 1)
    }

    @Test func anAcknowledgmentDoesNotFollowLaterRepliesOrDuplicateTheDurableAnswer() async throws {
        let (stage, demo, link, whereabouts) = try await stage(try #require(Asks.all["command"]?.first))
        try await button("Allow once", in: stage).press()
        let queue = whereabouts.questions(in: demo.store)
        try await until { !queue.receipts.isEmpty }
        let anchor = try #require(queue.receipts.first?.after)
        let earlier: [String: Any] = ["seq": 1, "id": anchor, "channel": "all", "ts_ms": 1,
            "author": "lead", "author_kind": "bot", "text": "The earlier reply"]
        let later: [String: Any] = ["seq": 3, "id": "later", "channel": "all", "ts_ms": 3,
            "author": "lead", "author_kind": "bot", "text": "A later reply"]
        link.showHistory(try Asks.text([earlier, later]))
        demo.store.retry([.chat(.lead)])
        await demo.store.settled()
        try await stage.settle()
        let heard = try await stage.heard()
        let acknowledgment = try #require(heard.first { $0.label == "You answered qa: Allow once" })
        let reply = try #require(heard.first { $0.label.contains("A later reply") })
        #expect(acknowledgment.frame.minY < reply.frame.minY)
        let durable: [String: Any] = ["seq": 2, "id": "durable", "channel": "all", "ts_ms": 2,
            "author": "forge", "author_kind": "forge", "text": "You allowed it once.",
            "approval": ["answers": ["id": 3]]]
        link.showHistory(try Asks.text([earlier, durable, later]))
        demo.store.retry([.chat(.lead)])
        await demo.store.settled()
        try await stage.settle()
        let now = try await stage.heard()
        #expect(!now.contains { $0.label == "You answered qa: Allow once" })
        #expect(now.count { $0.label == "You allowed it once." } == 1)
    }

    @Test func aChangedCommandMustBeReadToItsNewEnd() async throws {
        let (stage, demo, link, _) = try await stage(try #require(Asks.all["command"]?.first))
        let command = Array(repeating: "printf changed", count: 160).joined(separator: " && ")
        link.replace(json(Asks.permission("""
            {"kind":"command","line":"\(command)","asking":["printf"],"cwd":"/shop"}
            """)))
        demo.store.ask(.asks)
        await demo.store.settled()
        try await Task.sleep(for: Desk.rest * 2)
        try await stage.settle()
        #expect(try await !button("Allow once", in: stage).isOn)
        try await button("Allow once", in: stage).press()
        #expect(link.answers.isEmpty)
        #expect(try await stage.heard().contains { $0.label == "This ask changed. Read it again." })
        try await stage.scroll(listAt: 1)
        #expect(try await button("Allow once", in: stage).isOn)
    }

    @Test(.enabled(if: ProcessInfo.processInfo.environment["FORGE_SHOTS"] != nil),
          arguments: [ColorScheme.dark, .light])
    func anOldWaitingLinkOpensTheQuestionInTheMergedWindow(_ scheme: ColorScheme) async throws {
        let demo = try await Demo(link: QuestionLink(json(try #require(Asks.all["command"]?.first))))
        let setting = Setting(name: "window", scheme: scheme,
                              screen: CGSize(width: 1_180, height: 780), foot: 0, head: 0)
        let stage = try await Stage(DeskView(session: demo.session, opening: "waiting:3"),
                                    of: demo.session, setting)
        try await Task.sleep(for: Desk.rest * 2)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "Later" })
        #expect(!heard.contains { $0.label == "Waiting for you" })
        try stage.picture().keep("question-window-\(scheme)")
    }

    @Test(.enabled(if: ProcessInfo.processInfo.environment["FORGE_SHOTS"] != nil),
          arguments: Asks.all.keys.sorted(), [ColorScheme.dark, .light])
    func everyKindOverThePrompt(_ kind: String, _ scheme: ColorScheme) async throws {
        let ask = try #require(Asks.all[kind]?.first)
        let setting = Setting(name: "question", scheme: scheme,
                              screen: CGSize(width: 720, height: 780), foot: 0, head: 0)
        let (stage, _, _, _) = try await stage(ask, setting: setting)
        try stage.picture().keep("question-\(kind.replacing(", ", with: "-"))-\(scheme)")
    }

    @Test(.enabled(if: ProcessInfo.processInfo.environment["FORGE_SHOTS"] != nil),
          arguments: ["interrupted", "can_go_on", "not_starting"], [ColorScheme.dark, .light])
    func workWithoutAnAskUsesTheSameSlot(_ state: String, _ scheme: ColorScheme) async throws {
        let setting = Setting(name: "work", scheme: scheme, screen: CGSize(width: 720, height: 780), foot: 0, head: 0)
        let (stage, demo, link, whereabouts) = try await stage(try #require(Asks.all["command"]?.first), setting: setting)
        let status = state == "interrupted" ? "interrupted" : state == "can_go_on" ? "waiting" : "running"
        link.showRuns("""
            [{"number":7,"id":"r7","bot":"qa","channel":"#85","status":"\(status)",
              "standing":"\(state)","created_at_ms":1798108260000,"updated_at_ms":1798108300000,
              "card":85,"card_title":"Check the file in Excel"}]
            """)
        demo.store.retry([.runs])
        await demo.store.settled()
        whereabouts.questions(in: demo.store).open(.run(7))
        try await Task.sleep(for: Desk.rest * 2)
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label == "Later" })
        try stage.picture().keep("question-work-\(state)-\(scheme)")
    }

    @Test(.enabled(if: ProcessInfo.processInfo.environment["FORGE_SHOTS"] != nil),
          arguments: [ColorScheme.dark, .light])
    func laterAndTheEndOfADoneQuestion(_ scheme: ColorScheme) async throws {
        let setting = Setting(name: "done", scheme: scheme, screen: CGSize(width: 720, height: 780), foot: 0, head: 0)
        let (stage, _, _, _) = try await stage(try #require(Asks.all["done"]?.first), setting: setting)
        try await stage.scroll(listAt: 1)
        try await stage.settle()
        try stage.picture().keep("question-done-end-\(scheme)")
        try await button("Later", in: stage).press()
        try await stage.settle()
        try stage.picture().keep("question-later-\(scheme)")
    }

    @Test(.enabled(if: ProcessInfo.processInfo.environment["FORGE_SHOTS"] != nil),
          arguments: [ColorScheme.dark, .light])
    func theSharedPartFits402(_ scheme: ColorScheme) async throws {
        let ask = try #require(Asks.all["command"]?.first)
        let setting = Setting(name: "question", scheme: scheme,
                              screen: CGSize(width: 402, height: 874), foot: 0, head: 0)
        let (stage, _, _, _) = try await stage(ask, setting: setting)
        try stage.picture().keep("question-402-\(scheme)")
    }
}
