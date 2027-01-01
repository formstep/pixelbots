import ForgeText
import ForgeWire
import Foundation
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct ChatDecisionTests {
    private let history = #"""
        [
          {"seq":1,"id":"first","channel":"all","author":"backend-developer","author_kind":"bot","text":"The export is ready.","ts_ms":1798106400000},
          {"seq":2,"id":"defer","channel":"all","author":"you","author_kind":"you","text":"#83 skip for now","ts_ms":1798106460000},
          {"seq":3,"id":"confirm","channel":"all","author":"lead","author_kind":"bot","text":"I’ll keep #83 in Backlog. @backend-developer can pick it up later.","ts_ms":1798106520000},
          {"seq":4,"id":"ask","channel":"all","author":"forge","author_kind":"forge","text":"Question","ts_ms":1798106570000,"approval":{"asks":{"id":52,"what":"lead asks about the file format"}},"ended":{"kind":"question","command":false,"how":{"answered":{"answer":"once","edited":false}}}},
          {"seq":5,"id":"receipt","channel":"all","author":"forge","author_kind":"forge","text":"You answered lead: \"Keep the old format\"","ts_ms":1798106580000,"approval":{"answers":{"id":52}}}
        ]
        """#

    @Test(arguments: [Setting.dark, .light, .ax5])
    func theLeadFollowsAnotherBotAndCorrectionsAreDrafts(_ setting: Setting) async throws {
        let link = StagedLink(answers: [.channelHistory: history, .runList: "[]", .approvalList: "[]"], isWriting: false)
        let demo = try await Demo(link: link)
        let place = Whereabouts()
        let chat = demo.store.chat(.lead)
        place.questions(in: demo.store).record("Old receipt", ask: 52, after: "confirm")
        let stage = try await Stage(ChatScreen(session: demo.session, store: demo.store, talk: .lead),
                                    of: demo.session, setting, place)
        await demo.session.settled()
        try await stage.settle()
        try stage.picture().keep("chat-decision-\(setting.name)")
        let heard = try await stage.heard()
        #expect(!heard.contains { $0.label.contains("Old receipt") })
        #expect(heard.contains { $0.label.contains("file format") })
        #expect(heard.contains { $0.label.contains("Keep the old format") })
        if !setting.size.isAccessibilitySize {
            for name in ["backend-developer", "lead"] {
                #expect(heard.contains { $0.role == "AXHeading" && $0.label.hasPrefix(name + ",") && $0.label.contains(":") })
            }
            let instruction = try #require(heard.first { $0.label == "Change instruction" })
            instruction.press()
            try await stage.settle()
            #expect(chat.draft == ChatRevision.message(2, card: 83).beginning)
            chat.draft = ""
            try await stage.settle()
        }
        let change = try #require(try await stage.heard().first { $0.label == "Change decision" })
        #expect(change.frame.height >= Space.tap)
        #expect(change.frame.width <= setting.screen.width)
        change.press()
        try await stage.settle()
        #expect(chat.draft == ChatRevision.answer(52).beginning)
        #expect(try link.posts.isEmpty)
        #expect(chat.messages.count == 5)
    }

    @Test func noOldTextOrUnrelatedDraftGoesIntoARevision() async throws {
        let demo = try await Demo()
        let place = Whereabouts()
        let chat = demo.store.chat(.lead)
        let revision = ChatRevision.answer(9)
        chat.draft = "@tester keep this"
        #expect(revision.prepare(in: demo.store, at: place) != nil)
        #expect(chat.draft == "@tester keep this")
        chat.draft = ""
        let questions = place.questions(in: demo.store)
        questions.update([.ask(3)], isWriting: false)
        #expect(revision.prepare(in: demo.store, at: place) != nil)
        #expect(chat.draft.isEmpty && questions.shown == .ask(3))
        questions.later()
        #expect(revision.prepare(in: demo.store, at: place) == nil)
        chat.draft += "use grey"
        #expect(revision.prepare(in: demo.store, at: place) == nil)
        #expect(chat.draft == revision.beginning + "use grey")
        #expect(!chat.draft.contains("@"))
        #expect(Reading("Skip #83").singleCard == 83)
        #expect(Reading("Skip #83 and #84").singleCard == nil)
        #expect(Reading("Skip #83", most: 2).singleCard == nil)
        #expect(Reading("Skip `#83`").singleCard == nil)
    }

    @Test func wordsAloneAreNeverDecisions() throws {
        let data = Data(history.utf8)
        let messages = try Wire.decode([MessageInfo].self, from: data)
        var receipt = try #require(messages.last)
        #expect(receipt.decisionID == 52)
        receipt.authorKind = .known(.bot)
        #expect(receipt.decisionID == nil)
        receipt.approval = nil
        receipt.authorKind = .known(.forge)
        #expect(receipt.decisionID == nil)
        for (how, decision) in [(#""expired""#, false), (#""superseded""#, false), (#""later""#, false),
                                (#"{"answered":{"answer":"other","edited":false}}"#, false),
                                (#"{"answered":{"answer":"deny","edited":false}}"#, true)] {
            let json = """
                {"seq":1,"id":"a","channel":"all","author":"forge","author_kind":"forge","text":"You answered lead",
                "ts_ms":1,"approval":{"asks":{"id":5,"what":"Start?"}},
                "ended":{"kind":"question","command":false,"how":\(how)}}
                """
            let notice = try Wire.decode(MessageInfo.self, from: Data(json.utf8))
            #expect(notice.decisionID == (decision ? 5 : nil))
        }
    }
}
