import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct ModelChatTests {
    private let factory = ":model · gpt-6.1-sol · :model codex gpt-6.1-sol · :model claude sonnet · :model default · :model @bot"
    private let individual = ":model @tester · gpt-6.3-astra · individual model · saved"
    private let saved = ":model · gpt-6.1-sol · saved"

    @Test func onlyExplicitModelRequestsInLocalChat() async throws {
        let store = try await Demo().store
        let chat = Writer(store, .chat(.lead, .factorysChat))
        let request = "Use Sonnet for @tester."
        #expect(chat.whole("Use gpt-6.1-sol for @tester") == ":model @tester codex gpt-6.1-sol")
        #expect(chat.whole(request) == ":model @tester claude sonnet")
        #expect(chat.whole("Use GPT-6.1 Sol as the factory default.") == ":model codex gpt-6.1-sol")
        #expect(chat.whole("Use the factory default for @tester") == ":model @tester default")
        for words in ["Use Sonnet for @tester?", "Use Sonnet for @tester and @lead", "Use Sonnet for @missing.",
                      "Use Something for @tester.", "Use Sonnet for @tester.\nPlease review", "Do we use Sonnet for @tester?"] {
            #expect(chat.whole(words) == words)
        }
        let away = try await Demo(link: StagedLink(isWriting: false)).store
        #expect(Writer(away, .chat(.lead, .factorysChat)).whole(request) == request)
        #expect(Writer(store, .project("shop")).whole(request) == request)
        #expect(Writer(store, .page()).whole(request) == request)
        let file = FileContext(number: 7, name: "export.md", version: 3)
        #expect(Writer(store, chat.target, file: file).whole(request) == request + "\nfrom projects · file 7")
    }

    @Test func onlyRecognizedSavedStatusesGetAnAnswer() throws {
        var message = MessageInfo(author: "you", authorKind: .known(.you), text: factory)
        #expect(ModelReceipt(message)?.request == "What’s the factory’s default model?")
        #expect(ModelReceipt(message)?.answer.contains("GPT-6.1 Sol") == true)
        message.text = factory.replacingOccurrences(of: "· gpt-6.1-sol ·", with: "· factory defaults (Claude default) ·")
        #expect(ModelReceipt(message)?.answer.contains("default Claude model") == true)
        message.text = ":model @tester · sonnet · inherits factory"
        #expect(ModelReceipt(message)?.request == "Which model does @tester use?")
        message.text += " · saved"
        #expect(ModelReceipt(message)?.request == "Use the factory default for @tester.")
        for other in [individual + " extra", factory + "\n", "Explain " + factory, ":model @tester claude opus",
                      ":model @tester · no idea · individual model", ":model @@bot · opus · individual model", ":model @-a · opus · individual model",
                      ":model @a- · opus · individual model", ":model @a_b · opus · individual model"] {
            message.text = other
            #expect(ModelReceipt(message) == nil)
        }
        message.text = individual
        message.authorKind = .known(.bot)
        #expect(ModelReceipt(message) == nil)
        message.authorKind = .known(.you)
        message.runId = "run"
        #expect(ModelReceipt(message) == nil)
        #expect(ModelRequest.pending(":model @tester claude sonnet")?.words == "Use Sonnet for @tester.")
    }

    @Test func aDifferentProviderKeepsTheChoiceInactiveUntilItMatches() async throws {
        let store = try await Demo().store
        let chat = Writer(store, .chat(.lead, .factorysChat))
        func send(_ words: String) async throws -> ModelReceipt {
            let sent = await store.send(chat.whole(words), to: .lead)
            guard case .posted(let result) = sent else { throw CancellationError() }
            #expect(result.runs.isEmpty)
            return try #require(ModelReceipt(result.message))
        }
        let inactive = try await send("Use GPT-6.3 Astra for @tester.")
        #expect(inactive.answer.contains("inactive") && inactive.answer.contains("will use Opus"))
        _ = try await send("Use GPT-6.1 Sol as the factory default.")
        let active = try await send(":model @tester")
        #expect(active.request == "Which model does @tester use?")
        #expect(active.answer.contains("will use GPT-6.3 Astra"))
        let reset = try await send("Use the factory default for @tester.")
        #expect(reset.answer.contains("will use GPT-6.1 Sol"))
    }

    @Test(arguments: [false, true]) func savedSettingsReadAsAConversation(_ desk: Bool) async throws {
        let history = """
            [{"seq":1,"id":"a","channel":"all","author":"you","author_kind":"you","text":"\(saved)","ts_ms":1798106400000},
             {"seq":2,"id":"b","channel":"all","author":"you","author_kind":"you","text":"\(individual)","ts_ms":1798106520000}]
            """
        let link = StagedLink(answers: [.channelHistory: history, .approvalList: "[]", .runList: "[]", .resultList: "[]"],
                              isWriting: false)
        let session = Session(link: link, clock: .demo())
        let stage: Stage
        if desk {
            stage = try await Stage(DeskView(session: session, opening: "chat"), of: session,
                                    Setting(name: "mac", screen: CGSize(width: 1180, height: 780), foot: 0, head: 0))
        } else {
            let demo = try await Demo(link: link)
            stage = try await Stage(ChatScreen(session: demo.session, store: demo.store, talk: .lead),
                                    of: demo.session, .dark)
        }
        try await stage.settle()
        let heard = try await stage.heard().map(\.label).joined(separator: " ")
        try stage.picture().keep(desk ? "mac-models" : "phone-models")
        #expect(!heard.contains(":model"))
        #expect(heard.contains("Use GPT-6.1 Sol as the factory default."))
        #expect(heard.contains("Use GPT-6.3 Astra for"))
        #expect(heard.contains("will use GPT-6.3 Astra"))
        #expect(heard.contains("lead, Model settings"))
        #expect(try link.posts.isEmpty)
    }
}
