import AskSamples
import ForgeLink
import ForgeDemo
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI
@testable import ForgeWire

@MainActor @Suite(.serialized) struct PhoneTray {
    private func question(_ demo: Demo, id: Int, room: CGFloat = 1_300, whereabouts: Whereabouts = Whereabouts()) async throws -> Stage {
        let info = try #require(demo.store.asks.value?.first { $0.id == id })
        let stage = try await Stage(
            QuestionAsk(info: info, store: demo.store, seen: demo.seen(), room: room)
                .padding(Space.l), of: demo.session,
            .dark.with { $0.screen.height = 1_600 }, whereabouts)
        try await Task.sleep(for: .seconds(2.2))
        try await stage.settle()
        return stage
    }

    private func button(_ name: String, _ stage: Stage) async throws -> Stage.Heard {
        try #require(try await stage.heard().first { $0.label == name && $0.role == "AXButton" })
    }

    @Test(arguments: [Setting.dark, .largest])
    func commandPromptKeepsTheScopeBeforeEqualAnswers(_ setting: Setting) async throws {
        let demo = try await Demo()
        let info = try #require(demo.store.asks.value?.first { $0.id == 41 })
        let stage = try await Stage(
            QuestionAsk(info: info, store: demo.store, seen: demo.seen(), room: 1_600)
                .padding(Space.xl), of: demo.session, setting.with { $0.screen.height = 1_800 })
        let lines = try await stage.heard()
        try stage.picture().keep("command-prompt-\(setting.name)")
        for name in ["tester wants to run a command, shop · Check the file in Excel #85",
                     "cargo test --workspace --locked", "Folder, ~/code/shop", "Reason, “check the export”",
                     "Edit the command or save a rule on your Mac.", "Asked 10:31"] {
            #expect(lines.contains { $0.label == name }, "\(name)")
        }
        let scope = try #require(lines.first { $0.label == "Runs once as you on your Mac." })
        // Compare a single layout, before or after the read notice clears.
        let allow = try #require(lines.first { $0.role == "AXButton" && $0.label == "Allow once, asks for Face ID" }).frame
        let deny = try #require(lines.first { $0.role == "AXButton" && $0.label == "Deny, asks for Face ID" }).frame
        #expect(scope.frame.maxY <= min(allow.minY, deny.minY))
        #expect(allow.width == deny.width && allow.height == deny.height)
        #expect(allow.height >= Space.tap && !allow.intersects(deny))
        if setting.size.isAccessibilitySize {
            #expect(allow.maxY <= deny.minY)
        } else {
            #expect(allow.minY == deny.minY)
        }
    }

    @Test func anEnlargedPictureRefusesHeldAndVisibleAnswersThenRestoresThem() async throws {
        let demo = try await Demo()
        let stage = try await question(demo, id: 41)
        let allow = try await button("Allow once, asks for Face ID", stage)
        let info = try #require(demo.store.asks.value?.first { $0.id == 41 })
        let held = Giving(info, in: demo.store).give
        #expect(allow.isOn)
        demo.store.answerInteraction.isEnlarged = true
        try await stage.settle()
        #expect(try await !button("Allow once, asks for Face ID", stage).isOn)
        allow.press()
        held(.once)
        try await stage.settle()
        #expect(demo.store.answers.taken == 0)
        demo.store.answerInteraction.isEnlarged = false
        try await stage.settle()
        #expect(try await button("Allow once, asks for Face ID", stage).isOn)
    }

    @Test func doneSignsOnlyYesAndNotYetBeginsChatWithoutSending() async throws {
        let demo = try await Demo()
        let whereAt = Whereabouts()
        whereAt.tap(.projects)
        whereAt.push(.project("shop"))
        let stage = try await question(demo, id: 42, whereabouts: whereAt)
        #expect(try await button("Yes, done, asks for Face ID", stage).isOn)
        let no = try await button("Not yet", stage)
        #expect(no.isOn)
        demo.store.chat(.lead).draft = "keep the rounding"
        no.press()
        #expect(whereAt.tab == .chats)
        #expect(whereAt.open[.projects] == [.project("shop")])
        #expect(demo.store.chat(.lead).draft == "#80 keep the rounding")
        #expect(demo.store.chat(.lead).outgoing.isEmpty && demo.store.answers.taken == 0)
    }

    @Test func doneCannotBeAnsweredWithoutSigningOrWhileWriting() async throws {
        for means in [AnswerMeans.none, .unsigned, .keyGone] {
            let demo = try await Demo(link: StagedLink(answerMeans: means))
            let stage = try await question(demo, id: 42)
            #expect(try await !stage.heard().contains { $0.label == "Yes, done, asks for Face ID" && $0.isOn })
            #expect(demo.store.answers.taken == 0)
        }
        let demo = try await Demo()
        let stage = try await question(demo, id: 42)
        let yes = try await button("Yes, done, asks for Face ID", stage)
        let info = try #require(demo.store.asks.value?.first { $0.id == 42 })
        let held = Giving(info, in: demo.store).give
        demo.store.answerInteraction.writing(true, on: 43)
        try await stage.settle()
        #expect(try await !button("Yes, done, asks for Face ID", stage).isOn)
        #expect(try await !button("Not yet", stage).isOn)
        yes.press(); held(.once)
        try await stage.settle()
        #expect(demo.store.answers.taken == 0)
        demo.store.answerInteraction.writing(false, on: 43)
        try await stage.settle()
        #expect(try await button("Yes, done, asks for Face ID", stage).isOn)
    }

    @Test(arguments: [
        (#", "new_consequence": "not understood""#, "This version of the app can't show all of it. Updating the app may."),
        (#", "missed": {"onto":"main","why":"gone","at_ms":7,"again":true}"#, "Answer this on your Mac"),
        (#", "branch":{"name":"work","onto":"main","changed":{"files":1},"comes_in":{"folder":"shop","yours":"along","gone":true}}"#, "It takes no yes until there's a place to bring it."),
    ])
    func canonicalDoneRefusalsSurviveTheActualPanel(extra: String, reason: String) async throws {
        let asks = """
            [{"id":42,"requested_by":"code-reviewer","channel":"#80","created_at_ms":1,
              "shown":"ab", "ask":{"kind":"done","card":80,"title":"Refunds",
              "works_on":"code-reviewer","starts":[]\(extra)}}]
            """
        let demo = try await Demo(link: StagedLink(answers: [.approvalList: asks], answerMeans: DemoLink().answerMeans))
        let stage = try await question(demo, id: 42)
        let info = try #require(demo.store.asks.value?.first { $0.id == 42 })
        #expect(info.shown != nil)
        if extra.contains("new_consequence") { #expect(info.holdsMore) }
        let heard = try await stage.heard()
        #expect(!heard.contains { $0.label == "Yes, done, asks for Face ID" })
        #expect(heard.contains { $0.label.contains(reason) })
        Giving(info, in: demo.store).give(.once)
        await demo.session.settled()
        #expect(demo.store.answers.taken == 0)
    }

    @Test func missingSnapshotAndUnreadPreviewsCannotApproveDone() async throws {
        let missing = """
            [{"id":42,"requested_by":"code-reviewer","channel":"#80","created_at_ms":1,
              "ask":{"kind":"done","card":80,"title":"Refunds","works_on":"code-reviewer","starts":[]}}]
            """
        let demo = try await Demo(link: StagedLink(answers: [.approvalList: missing], answerMeans: DemoLink().answerMeans))
        let absent = try await question(demo, id: 42)
        #expect(try await !absent.heard().contains { $0.label == "Yes, done, asks for Face ID" && $0.isOn })
        let waiting = try await Demo(link: StagedLink(held: [.resultPicture], answerMeans: DemoLink().answerMeans))
        let unread = try await question(waiting, id: 42)
        #expect(try await !button("Yes, done, asks for Face ID", unread).isOn)
        #expect(waiting.store.answers.taken == 0)
    }

    @Test func growingDonePreviewsRequireTheirNewEndBeforeAnyHeldAnswer() async throws {
        let link = StagedLink(held: [.resultPicture], answerMeans: DemoLink().answerMeans)
        let demo = try await Demo(link: link)
        let stage = try await question(demo, id: 42, room: 380)
        let info = try #require(demo.store.asks.value?.first { $0.id == 42 })
        let held = Giving(info, in: demo.store).give
        #expect(try await !button("Yes, done, asks for Face ID", stage).isOn)
        link.release(.resultPicture)
        await demo.session.settled()
        try await stage.settle()
        let unread = try await button("Yes, done, asks for Face ID", stage)
        #expect(!unread.isOn)
        unread.press()
        // The canonical giver also owns the enlarged/writing/signature locks;
        // the panel's captured button must add current read proof on top.
        #expect(demo.store.answers.taken == 0)
        try await stage.scroll(narrowerThan: Setting.dark.screen.width)
        try await stage.settle()
        #expect(try await button("Yes, done, asks for Face ID", stage).isOn)
        demo.store.answerInteraction.isEnlarged = true
        held(.once)
        #expect(demo.store.answers.taken == 0)
    }

    @Test func theActualRootStackHasOneChatHead() async throws {
        let demo = try await Demo()
        let stage = try await Stage(RootView(session: demo.session, opening: "ask:41"), of: demo.session)
        try await Task.sleep(for: .seconds(2.2))
        try await stage.settle()
        let heard = try await stage.heard()
        #expect(heard.count { $0.label == "lead, opens its page" } <= 1)
        #expect(heard.contains { $0.label.hasPrefix("tester wants to run a command") })
        try stage.picture().keep("phone-root-chat-dark")
    }

    @Test func thePhoneDrawsEachQuestionInChat() async throws {
        let demo = try await Demo()
        for id in [41, 42, 43] {
            let whereAt = Whereabouts()
            whereAt.ask = id
            // The finished work fits a whole screen, pictures and all. On a
            // lower one its end is out of sight, which is what's asked below.
            let setting = id == 42 ? Setting.dark.with { $0.screen.height = 760 } : .dark
            let stage = try await Stage(
                FirstScreen(session: demo.session, tab: .chats), of: demo.session, setting, whereAt)
            try await Task.sleep(for: .seconds(2.2))
            try await stage.settle()
            #expect(whereAt.questions(in: demo.store).shown == .ask(id))
            let heard = try await stage.heard()
            #expect(heard.contains { $0.label == "Later" })
            let tabs = try #require(heard.first { $0.role == "AXTabGroup" }).frame
            #expect(tabs.maxY <= setting.screen.height - setting.foot + Space.hair)
            try stage.picture().keep("phone-tray-\(id)")
            if id == 42 {
                #expect(try await !button("Yes, done, asks for Face ID", stage).isOn)
                let before = try await button("Yes, done, asks for Face ID", stage).frame
                let consequence = try #require(heard.first { $0.label.contains("What comes in") || $0.label == "After, open picture" })
                #expect(consequence.frame.maxY <= before.minY, "answers follow all the result content, never in a separate pinned scroll")
                try await stage.scroll(narrowerThan: setting.screen.width - Phone.dockInset * 2)
                try await stage.settle()
                #expect(try await button("Yes, done, asks for Face ID", stage).isOn)
                let atEnd = try await stage.heard()
                for answer in atEnd where answer.label == "Not yet" || answer.label == "Yes, done, asks for Face ID" {
                    #expect(answer.frame.maxY < tabs.minY)
                }
                try stage.picture().keep("phone-tray-done-end")
            }
        }
    }
}
