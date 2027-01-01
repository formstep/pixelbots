import ForgeText
import ForgeWire
import SwiftUI
import Testing
@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct ChatAccuracyPictures {
    @Test(arguments: [Setting.dark, .light], [false, true])
    func newestHasASolidLegibleTargetOverLongProseAndTables(_ setting: Setting, _ table: Bool) async throws {
        let words = table
            ? "| Item | What changed |\\n| --- | --- |\\n" + String(repeating: "| Refund | Each item keeps its own total |\\n", count: 90)
            : String(repeating: "A long reply keeps its place while the reader looks at the earlier words.\\n\\n", count: 100)
        let link = StagedLink(answers: [
            .channelHistory: """
            [{"seq":1,"id":"mine","channel":"all","author":"you","author_kind":"you","text":"Read this earlier message","ts_ms":1},
             {"seq":2,"id":"long","channel":"all","author":"developer","author_kind":"bot","text":"\(words)","ts_ms":2},
             {"seq":3,"id":"last","channel":"all","author":"developer","author_kind":"bot","text":"The newest words.","ts_ms":3}]
            """, .approvalList: "[]", .runList: "[]"
        ], isWriting: false)
        let demo = try await Demo(link: link)
        let stage = try await Stage(ChatScreen(session: demo.session, store: demo.store, talk: .lead), of: demo.session, setting)
        let before = try #require(try await stage.heard().first { $0.role == "AXTextField" }).frame
        try await stage.scrollUp(by: 600)
        let heard = try await stage.heard()
        let button = try #require(heard.first { $0.label == "To the newest message" })
        #expect(button.frame.width >= Space.tap && button.frame.height >= Space.tap)
        #expect(heard.first { $0.role == "AXTextField" }?.frame == before, "browsing never moves the prompt")
        let picture = try stage.picture()
        let clearSide = CGRect(x: button.frame.midX - Space.l, y: button.frame.midY - Space.xs, width: Space.xs / 2, height: Space.s)
        #expect(picture.isOnly(.raised, in: clearSide, setting.scheme), "prose/table ink cannot cut through the disc")
        #expect(picture.has(.text, in: button.frame.insetBy(dx: Space.m, dy: Space.s), setting.scheme))
        try picture.keep("349-newest-\(table ? "table" : "prose")-\(setting.name)")
        button.press()
        #expect(try await stage.heard().contains { $0.label == "The newest words." })
        #expect(!(try await stage.heard().contains { $0.label == "To the newest message" }))
        #expect(demo.store.chat(.lead).draft.isEmpty)
    }

    @Test(arguments: [false, true], [ColorScheme.dark, .light])
    func macQuestionCentersOneLineAndTopAlignsALongHead(_ long: Bool, _ scheme: ColorScheme) async throws {
        let about = long ? String(repeating: "the original request with a long name ", count: 5) : "the plan"
        let link = QuestionLink("""
        [{"id":1,"requested_by":"developer","created_at_ms":1,
          "ask":{"kind":"question","about":"\(about)","question":"Which approach?","choices":["First","Second"]}}]
        """)
        let demo = try await Demo(link: link)
        let ask = try #require(demo.store.asks.value?.first)
        let queue = Questions()
        queue.update([.ask(ask.id)], isWriting: false)
        let page = AskPage(ask, AskPlace(), demo.store.leader, demo.seen().moment)
        let stage = try await Stage(
            AskView(page: page, look: demo.store.looks["developer"], talk: nil, isOn: false)
                .environment(\.isDesk, true).environment(\.promptQuestionQueue, queue)
                .padding(Space.l), of: demo.session,
            Setting(name: "mac-head", scheme: scheme, screen: CGSize(width: 760, height: 600), foot: 0, head: 0))
        let heard = try await stage.heard()
        let head = try #require(heard.first { $0.role == "AXHeading" })
        let later = try #require(heard.first { $0.label == "Later" })
        if long { #expect(abs(head.frame.minY - later.frame.minY) <= Space.hair) }
        else { #expect(abs(head.frame.midY - later.frame.midY) <= Space.hair) }
        try stage.picture().keep("349-mac-head-\(long ? "long" : "one-line")-\(scheme)")
    }
}
