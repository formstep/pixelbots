import ForgeLink
import ForgeWire
import Foundation
import Testing
@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized)
struct RecipientTests {
    @Test func onlyNamesOutsideCodeOverrideThePageBot() async throws {
        let writer = Writer(try await Demo().store, .bot("qa"))
        for text in [
            "@developer Please check", "As @qa-two did", "Why, @qa?", "Ask (@qa) and @lead",
            "Please check **@developer**.", "Ask @all", "Call @nobody-here",
            "```sh\n@qa\n```\nAsk @developer.", "A later block for @developer\n~~~\n@qa\n~~~",
            "[^a]: note ` @qa #62` and @developer #63",
            "/help", "!echo hi",
        ] {
            #expect(writer.whole(text) == text)
        }
        for text in [
            "Why?", "me@qa.com", "foo**@qa**", "Try `@qa`", "``@developer``", "```both```",
            "[^a]: note ` @developer #62`", "[^]: ordinary", "[^]: ordinary\nnext",
            "@9", "@-qa", "Never call `x @developer`.", "Later\n~~~\n@developer\n~~~",
        ] {
            #expect(writer.whole(text) == "@qa \(text)")
        }
    }

    @Test func aLeadingBlockKeepsItsOwnLine() async throws {
        let writer = Writer(try await Demo().store, .bot("qa"))
        for text in [
            "```sh\n@qa\n```", "~~~text\n@developer\n~~~", "````sh\n@developer\n````",
            "- ```\n  @developer\n  ```", "1. ```sh\n   @developer\n   ```",
            "- + ~~~\n    @developer\n    ~~~", "> ```\n> @qa\n> ```", "> 1) ~~~\n>    @developer\n>    ~~~",
            "1. item\n    > ```\n    > @developer #62\n    > ```",
            "- item\n    > ~~~\n    > #62\n    > ~~~",
            "# title <!--\n` @developer #62` -->\n#63",
            "## \r\n` @developer #62`",
            "[^note]: text <!--\n` @developer #62` -->\n#63",
            "<!--\n# title\n` #62` -->\n#63",
            "~~~\n@developer", "```sh\r\n@developer\r\n```",
        ] {
            #expect(writer.whole(text).utf8.elementsEqual("@qa\n\(text)".utf8))
        }
    }

    @Test func aTableRetainsTheCodeInItsCells() async throws {
        let writer = Writer(try await Demo().store, .bot("qa"))
        for text in [
            "| A |\n|---|\n| ` @developer #62` |",
            "> | A |\n> |---|\n> | ` @developer #62` |",
            "> > | A |\n> > |---|\n> > | ` @developer #62` |",
            "| A |\n|---|\n| `#62` |", "| ` #62` |", "> | ` #62` |",
            "H | B\n-- | --\n| ` @developer #62` | x |",
            "> H | B\n> -- | --\n> | ` @developer #62` | x |",
            "> H | B\n-- | --\n| ` #62` | x |",
        ] {
            #expect(writer.whole(text) == "@qa\n\(text)")
        }
        for text in [
            "> ~~~\n  > @developer", "> ~~~\n> > @developer",
            "> | A |\n> |---|\n> | @developer |",
            "| A |\n|---|\n> | ` @developer` |",
        ] {
            #expect(writer.whole(text) == text)
        }
    }

    @Test func commandsSourcesAndCardsKeepTheirDestination() async throws {
        let store = try await Demo().store
        let page = Writer(store, .bot("qa"))
        #expect(page.whole("   /help  ") == "/help")
        #expect(page.whole("\n !echo hello  ") == "!echo hello")
        let about = Writer(store, .page(from: "from factory"))
        #expect(about.whole("  Why? ") == "Why?\nfrom factory")
        let own = Writer(store, .ask(Asker(bot: "qa", card: 85, isItsOwn: true)))
        #expect(own.talk == .card(85))
        #expect(own.whole("Why?") == "Why?")
        let other = Writer(store, .ask(Asker(bot: "qa", card: 85)))
        #expect(other.talk == .card(85))
        #expect(other.whole("Why?") == "@qa Why?")
        #expect(other.whole("Why, @developer?") == "Why, @developer?")
    }

    @Test(arguments: [
        ("@qa\n> | A |\n> |---|\n> | ` @developer #62` |", "@qa\n> | A |\n> |---|\n> | ` @developer #62` |"),
        ("@qa [^a]: note ` @developer #62`", "@qa [^a]: note ` @developer #62`"),
        ("  @developer Please check \n", "@developer Please check"),
        (" \n@qa\n~~~sh\n@developer\n~~~ \n", "@qa\n~~~sh\n@developer\n~~~"),
    ])
    func previewAndSendAgreeInTheOneChat(draft: String, expected: String) async throws {
        let link = StagedLink(isWriting: false)
        let demo = try await Demo(link: link)
        let whereabouts = Whereabouts()
        whereabouts.tap(.chats)
        whereabouts.questions(in: demo.store).later()
        demo.store.chat(.lead).draft = draft
        let screen = FirstScreen(session: demo.session, tab: .chats)
        let stage = try await Stage(screen, of: demo.session, .dark, whereabouts)
        try await until { link.calls.contains(.channelPreview) }
        let send = try #require(try await stage.heard().first { $0.label == "Send" })
        send.press()
        try await until { link.calls.contains(.channelPost) }
        let preview = try #require(try link.previews.last)
        let posted = try #require(try link.posts.first)
        #expect(try link.posts.count == 1)
        #expect(preview.requestId == nil && posted.requestId != nil)
        #expect(preview.channel == "all" && posted.channel == preview.channel)
        #expect(preview.text.utf8.elementsEqual(expected.utf8))
        #expect(posted.text.utf8.elementsEqual(preview.text.utf8))
    }
}
