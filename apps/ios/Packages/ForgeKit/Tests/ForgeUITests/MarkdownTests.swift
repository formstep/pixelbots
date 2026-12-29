import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// Where each block of a text stands.
@Suite struct MarkdownParts {
    private func parts(_ text: String) -> [MarkdownPart] {
        MarkdownPart.all(of: Markup(text))
    }

    @Test func whatIsUnderAnItemKeepsItsMarkersRoom() {
        let all = parts("- a\n  ```\n  b\n  ```\n10. c\n    - [x] d\n      e\nf")
        #expect(all.map(\.own) == [[.bullet], [], [.number("10.")], [.task(isDone: true)], [], []])
        #expect(
            all.map(\.under) == [
                [], [.bullet], [], [.number("10.")], [.number("10."), .task(isDone: true)], [],
            ])
        #expect(all.map(\.gap) == [0, Space.m, Space.m, Space.m, 0, Space.m])
    }

    @Test func codeOnABulletsLineIsBesideIt() {
        let all = parts("- 1. ```sh\n     ls\n     ```\n- b\n- c")
        #expect(all.map(\.own) == [[.bullet, .number("1.")], [.bullet], [.bullet]])
        #expect(all.map(\.gap) == [0, Space.m, Space.s])
    }

    @Test func aQuotesLinesGoOnThroughTheGapsInIt() {
        let all = parts("- a\n  > b\n  >\n  > ```\n  > c\n  > ```\n  > > - d\n  > > > > > e\nf")
        #expect(all.map(\.quotes) == [0, 1, 1, 2, 3, 0])
        #expect(all.map(\.quotesOver) == [0, 0, 1, 1, 2, 0])
        #expect(all.map(\.around) == [[], [.bullet], [.bullet], [.bullet], [.bullet], []])
        #expect(all.map(\.under) == [[], [], [], [], [.deeper(2)], []])
        #expect(all[3].own == [.bullet])
        #expect(all.dropFirst().allSatisfy { $0.gap == Space.m })
        // Two quotes with room between them are two.
        #expect(parts("> a\n\n> b").map(\.quotesOver) == [0, 0])
    }

    @Test func aListSetInFarLeavesRoomForItsWords() {
        let deep = (0..<40).map { String(repeating: "  ", count: $0) + "- a" }
        #expect(parts(deep.joined(separator: "\n")).map(\.under.count).max() == 8)
    }

    @Test func eachLineStaysALine() {
        #expect(parts("a\nb\n\nc").map(\.gap) == [0, 0, Space.m])
    }
}

/// What a tap on an address asks, and how a text's words are drawn.
@MainActor
@Suite struct MarkdownWords {
    private func words(_ text: String, _ style: MarkdownStyle = .read) -> AttributedString {
        let markup = Markup(text)
        guard case .line(let line)? = markup.blocks.first else { return "" }
        let ink = Ink(
            markup: markup, cards: [], measures: Measures(.large), scheme: .dark, style: style)
        return ink.words(of: line)
    }

    private func links(_ text: String) -> [String] {
        let words = words(text)
        return words.runs[\.link].compactMap { url, range in
            url.map { "\(String(words[range].characters)) > \($0.absoluteString)" }
        }
    }

    @Test func anAddressOpensWhereItSays() {
        #expect(links("See https://x.y/a_(b).") == ["https://x.y/a_(b) > https://x.y/a_(b)"])
        #expect(links("[the guide](https://x.y/a)") == ["the guide > https://x.y/a"])
        #expect(links("![Export](https://x.y/a.png)") == ["https://x.y/a.png > https://x.y/a.png"])
        #expect(
            links("[![a](https://x.y/p.png)](https://x.y/a)")
                == ["a > https://x.y/a", "https://x.y/p.png > https://x.y/p.png"])
        // Only what Safari opens is a link.
        for text in ["![a](/b)", "![a](file:///b)", "[a](javascript:b)", "`https://x.y`", "ftp://x.y"] {
            #expect(links(text) == [], "\(text)")
        }
    }

    @Test func whatIsDrawnIsReadWithoutMarks() {
        let read = { (text: String) in String(self.words(text).characters) }
        #expect(read("![Export button](https://x.y/a.png)") == "picture Export button (https://x.y/a.png)")
        #expect(read("[^1]: a **note**") == "[^1]: a note")
        #expect(read("- [x] ~~two~~ _good words_") == "two good words")
    }

    /// In yours the bots you name stand out, and in code none do.
    @Test func aBotYouNameStandsOut() {
        let measures = Measures(.large)
        let yours = words("Ask @qa and @nobody, not `@qa`", .yours(naming: ["qa"]))
        let strong = yours.runs.filter { $0.font == measures.strong(.body) }
        #expect(strong.map { String(yours[$0.range].characters) } == ["@qa"])
        #expect(yours.runs.contains { $0.backgroundColor == Paint.raised.color(.dark) })
    }
}

/// docs/design/ios/chat-markdown-mine.html, chat-markdown-bot.html and
/// chat-markdown-quote-table.html, drawn.
@MainActor
@Suite(.serialized) struct MarkdownPictures {
    private static let mine = """
        **Why:** shops in Norway open the CSV in Excel, see `export.rs`.

        ## What it should do
        - [ ] Semicolons, by the shop's country
          ```sh
          cargo test export
          ```
        - [x] Say it under the button

        | Country | Separator |
        |---|---|
        | Norway, Germany | `;` |
        | all others | `,` |

        Format: https://docs.example.com/csv
        """
    private static let bots = """
        **✓ Done**, both of them. 2 * 3 stays, and so does *.rs

        - ```sh
          cargo test export
          ```

        > The log says:
        > ```text
        > 2 passed
        > ```
        > > so it's in

        ![Export button](https://docs.example.com/a.png)

        [^1]: a note, with its marks read
        """
    private static let quote = """
        > The check returned:
        >
        > Country | Separator
        > ---|---
        > Norway, Germany | `;`
        > all others | `,`
        >
        > > Open the exported file.
        > >
        > > > Keep the shop's original separator.
        > > > > A deeper quote keeps its visible marker.

        The table scrolls alone. These words do not.
        """

    private func stage(_ author: String, _ text: String, _ setting: Setting) async throws -> Stage {
        let message = try String(decoding: JSONEncoder().encode(text), as: UTF8.self)
        let link = StagedLink(answers: [
            .channelHistory: """
            [{"seq": 1, "id": "m", "channel": "shop", "ts_ms": 1798109000000, "author": "\(author)",
              "author_kind": "\(author == "you" ? "you" : "bot")", "approval": null, "text": \(message)}]
            """, .approvalList: "[]", .runList: "[]",
        ], isWriting: false)
        let session = try await Demo(link: link).session
        let whereabouts = Whereabouts()
        whereabouts.tap(.projects)
        return try await Stage(
            PushedScreen(session: session, place: .chat("shop"), tab: .projects), of: session,
            setting, whereabouts, at: .chat("shop"))
    }

    @Test func eachIsDrawnAsInItsMockup() async throws {
        for setting in Setting.drawn {
            for (name, author, text) in [
                ("mine", "you", Self.mine), ("bot", "developer", Self.bots),
                ("quote-table", "developer", Self.quote),
            ] {
                let stage = try await stage(author, text, setting)
                let end = try stage.picture()
                try end.keep("chat-markdown-\(name)-end-\(setting.name)")
                try await stage.scrollUp(by: 4_000)
                let top = try stage.picture()
                try top.keep("chat-markdown-\(name)-\(setting.name)")
                #expect(end.has(.text, setting.scheme) && top.has(.muted, setting.scheme))
            }
        }
    }

    /// Yours is one bubble, as wide as the page once it holds code, and its
    /// code has no colors.
    @Test func yoursStaysOneBubble() async throws {
        let drawn = try await stage("you", Self.mine, .dark).picture()
        for paint in [Paint.codeName, .codeString, .codeKeyword] {
            #expect(!drawn.has(paint, .dark), "\(paint)")
        }
        let words = try await stage("you", "**Yes**, and _soon enough_.", .dark)
        let heard = try await words.heard()
        #expect(heard.contains { $0.label.hasPrefix("You, ") && $0.label.hasSuffix(", Yes, and soon enough.") })
        let left = CGRect(x: Space.margin, y: Stage.bar, width: Space.margin, height: 100)
        #expect(!(try words.picture().has(.panel, in: left)), "a few words don't need the page")
    }

    @Test func aTablesCellIsHeardWithItsColumn() async throws {
        let heard = try await stage("you", Self.mine, .dark).heard().map(\.label)
        for words in [
            "Country", "Country: Norway, Germany", "Separator: ;", "not completed", "completed",
        ] {
            #expect(heard.contains { $0.contains(words) }, "\(words): \(heard)")
        }
        #expect(heard.contains { $0.hasPrefix("You, ") })
        #expect(heard.contains { $0.contains("https://docs.example.com/csv") }, "the whole address")
        #expect(!heard.contains { $0.contains("**") || $0.contains("```") || $0.contains("☐") })
    }

    /// A bare address is as high to hit as a button: over each of its lines
    /// and under it, a tap does what the system does with one on its words.
    /// A test's process can't tap: a click ends it.
    @Test func aBareAddressIsEasyToHit() async throws {
        let address = "https://docs.example.com/" + String(repeating: "a", count: 60)
        let markup = Markup("See \(address) and [this](https://x.y).")
        guard case .line(let line)? = markup.blocks.first else { return }
        let ink = Ink(markup: markup, cards: [], measures: Measures(.large), scheme: .dark)
        for isSelectable in [false, true] {
            var found: [(url: URL, rect: CGRect)] = []
            let words = Text(tapping: ink.words(of: line))
            let text = Group {
                if isSelectable { words.textSelection(.enabled) } else { words }
            }.overlayPreferenceValue(Text.LayoutKey.self) { layouts in
                GeometryReader { room in
                    let _ = found = ReachOfAddresses.lines(layouts, room)
                    Color.clear
                }
            }
            _ = try await Stage(text, of: Demo().session)
            #expect(found.count > 1, "it's more than a line wide")
            #expect(found.allSatisfy { $0.url.absoluteString == address })
            #expect(found.allSatisfy { $0.rect.height > 10 && $0.rect.height < Space.tap })
        }
        let area = OverAndUnder(middle: 24).path(in: CGRect(x: 0, y: 0, width: 80, height: 44))
        #expect([4, 40].allSatisfy { area.contains(CGPoint(x: 40, y: $0)) })
        #expect(!area.contains(CGPoint(x: 40, y: 22)), "the words are the system's to tap")
    }

    @Test func aLineWithABareAddressHasRoomForIt() async throws {
        let heard = try await stage("you", "https://x.y/a", .dark).heard()
        let line = try #require(heard.first { $0.label.contains("https://x.y/a") && $0.frame.width < 300 })
        #expect(line.frame.height >= Space.tap, "\(line.frame)")
    }

    /// The question has the whole address, however long.
    @Test func theQuestionHasTheWholeAddress() throws {
        let address = "https://docs.example.com/" + String(repeating: "a", count: 500) + "?b=c#d"
        #expect(AsksToOpen.question(try #require(URL(string: address))) == "Open \(address)?")
    }

    /// A long message in your bubble is cut nowhere, at any size.
    @Test func noLineOfYoursIsCut() async throws {
        for setting in [Setting.dark, .largest, .ax5] {
            let words = String(repeating: "Some words that wrap here. ", count: 6)
            let text = "\(words)\n\n```\n\(words)\n```\n\n- \(words)"
            let stage = try await stage("you", text, setting)
            let heard = try await stage.heard().filter { $0.label.contains("Some words") }
            let line = Measures(setting.size).footnote.line
            #expect(heard.count == 3)
            #expect(heard.allSatisfy { $0.frame.height > 3 * line }, "\(setting.name)")
        }
    }
}
