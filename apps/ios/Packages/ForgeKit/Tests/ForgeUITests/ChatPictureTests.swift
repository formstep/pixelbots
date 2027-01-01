import ForgeWire
import SwiftUI
import Testing
@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// The one Chat. Card/project conversations and bot prompts are removed;
/// their Talk and reading replacements are covered by SimplePhone/PhoneWork.
@MainActor @Suite(.serialized) struct ChatPictures {
    private func stage(_ demo: Demo, _ setting: Setting = .dark) async throws -> Stage {
        let whereAt = Whereabouts()
        whereAt.questions(in: demo.store).later()
        return try await Stage(FirstScreen(session: demo.session, tab: .chats),
            of: demo.session, setting, whereAt)
    }

    @Test func aVeryLongMessageOpensOnItsOwn() async throws {
        let text = String(repeating: "Twelve words that go on and on until the message is long. ", count: 300)
        let demo = try await Demo(link: StagedLink(answers: [
            .channelHistory: """
            [{"seq":1,"id":"m","channel":"all","ts_ms":1798109000000,"author":"lead",
              "author_kind":"bot","approval":null,"text":"\(text)"}]
            """, .approvalList: "[]", .runList: "[]"], isWriting: false))
        let heard = try await stage(demo).heard()
        let count = text.count.formatted(.number.locale(Locale(identifier: "en_US")))
        #expect(heard.contains { $0.label == "Show all \(count) characters" })
    }

    @Test func aChatOpensAtWhatYouJustSent() async throws {
        let demo = try await Demo()
        _ = await demo.store.send("Look at the header row @backend-developer", to: .lead)
        let heard = try await stage(demo).heard()
        let yours = try #require(heard.last { $0.label.contains("Look at the header row") })
        let prompt = try #require(heard.first { $0.role == "AXTextField" })
        #expect(yours.frame.maxY < prompt.frame.minY)
        #expect(!heard.contains { $0.label == "To the newest message" })
    }

    @Test func aReplyStaysFollowedWhileItsWritten() async throws {
        let demo = try await Demo(link: StagedLink(answers: [
            .channelHistory: "[]", .approvalList: "[]", .runList: "[]"], isWriting: false))
        let stage = try await stage(demo)
        let chat = demo.store.chat(.lead)
        var part = 0
        func writeMore() -> String {
            part += 1
            let marker = "Stream mark \(part)."
            demo.store.take(RunDelta(factory: "acme", run: 901, runId: "stream", reply: 0,
                bot: "lead", channel: "all", text: "\n\nStream part \(part). "
                    + String(repeating: "Words that make this reply longer. ", count: 45)
                    + "\n\n" + marker))
            return marker
        }
        func expectFollowed(_ marker: String) async throws {
            let heard = try await stage.heard()
            let last = try #require(heard.first { $0.label == marker })
            let prompt = try #require(heard.first { $0.role == "AXTextField" })
            #expect(last.frame.minY > Stage.bar && last.frame.maxY < prompt.frame.minY)
            #expect(!heard.contains { $0.label == "To the newest message" })
        }
        for _ in 0..<3 { try await expectFollowed(writeMore()) }
        #expect(chat.replies.count == 1)
        try await stage.scrollUp(by: 300)
        let before = try await stage.heard()
        let mark = try #require(before.first { $0.label.hasPrefix("Stream part") && $0.frame.intersects(
            CGRect(x: 0, y: Stage.bar, width: Setting.dark.screen.width, height: 300)) })
        let latest = writeMore()
        let after = try await stage.heard()
        let stayed = try #require(after.first { $0.label == mark.label })
        #expect(abs(stayed.frame.minY - mark.frame.minY) < 1)
        try #require(after.first { $0.label == "To the newest message" }).press()
        try await expectFollowed(latest)
        try await expectFollowed(writeMore())
    }

    @Test func aTapOnABotWritesItsName() async throws {
        let demo = try await Demo()
        demo.store.chat(.lead).draft = "Look at the header row @ba"
        let stage = try await stage(demo)
        try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label == "backend-developer" }).press()
        let heard = try await stage.heard()
        #expect(heard.first { $0.role == "AXTextField" }?.value == "Look at the header row @backend-developer ")
        #expect(!heard.contains { $0.role == "AXButton" && $0.label == "backend-developer" })
    }

    @Test func whatIsntSentStaysAndSaysWhy() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        let refusal = "the factory acme is being loaded again; try in a moment"
        link.refuse(.channelPost, refusal)
        _ = await demo.store.send("Then the @backend-developer builds it.", to: .lead)
        let refused = try await stage(demo).heard()
        #expect(refused.contains { $0.label == refusal })
        let buttons = refused.filter { ["Send again", "Delete"].contains($0.label) }
        #expect(buttons.count == 2 && buttons.allSatisfy { $0.frame.height >= Space.tap })
        link.lose(.macAway)
        try await until { demo.session.reach != nil }
        _ = await demo.store.send("And one more.", to: .lead)
        let held = try await stage(demo).heard()
        #expect(held.contains { $0.label == "Not sent yet" })
        #expect(!held.contains { $0.label == "Send" && $0.frame.minX < Setting.dark.screen.width / 2 })
        let head = try #require(demo.session.reach).head
        #expect(held.contains { $0.label.hasPrefix(head) })
    }

    @Test(arguments: [
        ("Ask @ba", ["backend-developer"]),
        ("@backend-developer look at #83", ["Sending starts backend-developer"]),
        ("@nobody look", ["nobody"]),
    ])
    func theLineOverThePromptSaysWhoStarts(text: String, says: [String]) async throws {
        let demo = try await Demo()
        demo.store.chat(.lead).draft = text
        let stage = try await stage(demo, .dark.with { $0.foot = Setting.keyboard })
        try await stage.write()
        try await Task.sleep(for: .milliseconds(400))
        let heard = try await stage.heard().map(\.label)
        for words in says { #expect(heard.contains { $0.localizedStandardContains(words) }) }
    }
}
