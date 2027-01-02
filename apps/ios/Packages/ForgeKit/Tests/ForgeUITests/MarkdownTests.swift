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

    /// The reader counts a tab as four columns.
    @Test func whatFollowsCodeAfterATabStaysUnderItsItem() {
        let all = parts("- \t1. ```sh\n\t   ls\n\t   ```\n      more\n- b")
        #expect(all.map(\.own) == [[.bullet, .number("1.")], [], [.bullet]])
        #expect(all.map(\.under) == [[], [.bullet], []], "more is under the first, not the second")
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
        #expect(
            links("[See ![p](https://x.y/p.png) here](https://x.y/a)")
                == [
                    "See  > https://x.y/a", "p > https://x.y/a",
                    "https://x.y/p.png > https://x.y/p.png",
                ])
        // Never the next link's.
        #expect(
            links("https://x.y/b ![p](https://x.y/p.png) or [c](https://x.y/c)")
                == [
                    "https://x.y/b > https://x.y/b", "https://x.y/p.png > https://x.y/p.png",
                    "c > https://x.y/c",
                ])
        #expect(links("[/b](/b)![p](/p) or [c](https://x.y/c)") == ["c > https://x.y/c"])
        // All of a link's words point to its address.
        #expect(
            links("[a **b** `c` d](https://x.y/a)")
                == ["a b  > https://x.y/a", " d > https://x.y/a"])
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
        let yours = words("Ask @qa and @nobody, not `@qa`", .yours(naming: ["qa"], hasMenu: true))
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
        if let store = session.shown { whereabouts.questions(in: store).later() }
        return try await Stage(
            FirstScreen(session: session, tab: .chats), of: session, setting, whereabouts)
    }

    @Test func eachIsDrawnAsInItsMockup() async throws {
        for setting in [Setting.dark, .light] {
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
        let yours = try #require(heard.first { $0.label.hasPrefix("You, ") }).frame
        let left = CGRect(x: Space.margin, y: yours.minY, width: Space.margin, height: yours.height)
        #expect(try words.picture().isOnly(.canvas, in: left), "a few words don't need the page")
    }

    @Test func aTablesCellIsHeardWithItsColumn() async throws {
        let all = try await stage("you", Self.mine, .dark).heard()
        // Level 1 is Forge's own, over a card's text.
        let heads = all.filter { $0.role == "AXHeading" && $0.level != nil }
        #expect(heads.map(\.level) == [2, 2, 2])
        #expect(Set(heads.map(\.label)) == ["What it should do", "Country", "Separator"])
        let heard = all.map(\.label)
        for words in [
            "Country", "Country: Norway, Germany", "Separator: ;", "not completed", "completed",
        ] {
            #expect(heard.contains { $0.contains(words) }, "\(words): \(heard)")
        }
        #expect(heard.contains { $0.hasPrefix("You, ") })
        #expect(heard.contains { $0.contains("https://docs.example.com/csv") }, "the whole address")
        #expect(!heard.contains { $0.contains("**") || $0.contains("```") || $0.contains("☐") })
    }

    /// A long cell wraps where the words around its table do.
    @Test func aLongCellIsAsWideAsTheTextAroundIt() async throws {
        // Without a space every line but the last is full.
        let long = String(repeating: "i", count: 300)
        for setting in [Setting.dark, .light] {
            let heard = try await stage(
                "developer", "| Row |\n|---|\n| \(long) |\n\nAfter it.", setting).heard()
            let cell = try #require(heard.first { $0.label.contains(long) }).frame
            // With a table in it the bubble is as wide as the screen's text.
            let text = setting.screen.width - 2 * (Space.margin + Space.l)
            #expect(cell.minX == Space.margin + Space.l, "\(setting.name)")
            #expect(cell.width <= text && cell.width > text - Space.s, "\(cell.width) of \(text)")
        }
    }

    /// Where a text's links and its lines are.
    private struct Laid {
        var links: [LinkLine] = []
        var lines: [CGRect] = []
        var room = CGRect.zero

        var reaches: [CGRect] { links.map { $0.reach(in: room) } }
    }

    private func laid(_ text: String, isSelectable: Bool) async throws -> Laid {
        let markup = Markup(text)
        guard case .line(let line)? = markup.blocks.first else { return Laid() }
        let ink = Ink(markup: markup, cards: [83], measures: Measures(.large), scheme: .dark)
        let words = Text(tapping: ink.words(of: line))
        var laid = Laid()
        let drawn = Group {
            if isSelectable { words.textSelection(.enabled) } else { words }
        }
        .frame(minHeight: Space.tap)
        .overlayPreferenceValue(Text.LayoutKey.self) { layouts in
            GeometryReader { room in
                let _ = {
                    laid.room = CGRect(origin: .zero, size: room.size)
                    laid.links = LinkLine.all(layouts, room)
                    laid.lines = layouts.flatMap { one in
                        let origin = room[one.origin]
                        return one.layout.map {
                            $0.typographicBounds.rect.offsetBy(dx: origin.x, dy: origin.y)
                        }
                    }
                }()
                Color.clear
            }
        }
        _ = try await Stage(drawn, of: Demo().session)
        return laid
    }

    /// A bare address on a line of its own is as high to hit as a button. A
    /// test's process can't tap: a click ends it.
    @Test func aBareAddressIsEasyToHit() async throws {
        for isSelectable in [false, true] {
            let one = try await laid("https://x.y/a", isSelectable: isSelectable)
            let line = try #require(one.links.first)
            #expect(one.links.count == 1 && line.url.absoluteString == "https://x.y/a")
            #expect(line.rect.height > 10 && line.rect.height < Space.tap)
            #expect(abs(one.reaches[0].height - Space.tap) < 1, "\(one.reaches)")
        }
    }

    /// A tap opens the link it's on: each covers all its words, none of
    /// another's, and nothing beside it.
    @Test func aLinkLeavesItsNeighborsAlone() async throws {
        let address = "https://docs.example.com/" + String(repeating: "a", count: 60)
        for isSelectable in [false, true] {
            for text in [
                "[The guide that says how this all works](https://x.y) \(address)",
                "\(address) and then [the guide that says how this all works](https://x.y)",
                "See https://x.y/a and [the guide that says how this all works, whole](https://x.y)",
                "It's #83 that has this, with \(address) and once more #83",
            ] {
                let laid = try await laid(text, isSelectable: isSelectable)
                #expect(laid.lines.count > 1 && laid.links.count > 1, "\(text)")
                for (at, area) in laid.reaches.enumerated() {
                    #expect(area.insetBy(dx: 0, dy: -0.5).contains(laid.links[at].rect), "\(text)")
                    #expect(area.width == laid.links[at].rect.width, "\(text)")
                    // A blank at a line's end stands outside.
                    #expect(laid.room.insetBy(dx: -Space.s, dy: -0.5).contains(area), "\(text): \(area)")
                    for (other, line) in laid.links.enumerated() where other != at {
                        let shared = area.intersection(line.rect)
                        #expect(
                            shared.isEmpty || shared.height < 0.5 || shared.width < 0.5,
                            "\(text): \(area), \(line)")
                    }
                }
            }
        }
        // As far as its text's room where no line is, and halfway to one.
        let url = try #require(URL(string: "https://x.y"))
        let rect = CGRect(x: 0, y: 40, width: 80, height: 20)
        let room = CGRect(x: 0, y: 0, width: 80, height: 100)
        let reach = { (over: CGFloat?, under: CGFloat?) in
            let area = LinkLine(url: url, rect: rect, over: over, under: under).reach(in: room)
            return [area.minY, area.maxY]
        }
        #expect(reach(nil, nil) == [0, 100] && reach(36, 64) == [38, 62])
        #expect(reach(nil, 64) == [0, 62] && reach(36, nil) == [38, 100])
    }

    /// The lines say where their links are, and what's over all of them
    /// takes the taps: a card's number too. In the Mac app nothing does,
    /// where a link is the system's to click.
    @Test func everyLinkOfATextTakesItsTapsOverAllLines() async throws {
        let text = "#83 first\n[Two](https://x.y/2)\nwords\n\nhttps://x.y/3\n\n- a list's #83"
        for isDesk in [false, true] {
            var said: [String] = []
            let view = MarkdownView(text: text, cards: [83])
                .overlayPreferenceValue(LinkAreas.self) { areas in
                    let _ = said = areas.map(\.url.absoluteString)
                    Color.clear
                }
                .environment(\.isDesk, isDesk)
            _ = try await Stage(view, of: Demo().session)
            let all = ["forge-card:83", "https://x.y/2", "https://x.y/3", "forge-card:83"]
            #expect(said == (isDesk ? [] : all))
        }
    }

    /// What's added to a line for its links leaves it to be heard.
    @Test func aLineWithALinkIsHeardWhole() async throws {
        for text in ["See #83 now", "https://x.y/3", "[Two](https://x.y/2) and more"] {
            let view = MarkdownView(text: text, cards: [83])
            let heard = try await Stage(view, of: Demo().session).heard().map(\.label)
            let first = text.split(separator: "]")[0].drop { $0 == "[" }
            #expect(heard.count == 1 && heard[0].hasPrefix(first), "\(text): \(heard)")
        }
    }

    /// As many as fit in what a chat shows of a message, all on one line.
    @Test func aThousandAddressesAreDrawn() async throws {
        let text = (0..<1_000).map { "http://a.b/\($0 % 10)" }.joined(separator: " ")
        #expect(text.count > 11_000 && text.count < 12_000 + 1_000)
        for author in ["you", "developer"] {
            let stage = try await stage(author, text, .dark)
            #expect(try stage.picture().has(.markLink, .dark), "\(author)")
        }
    }

    // MARK: A long message of yours

    /// A pasted log of 17,400 characters.
    private static let log = String(
        (1...400).map { "10:46:01 INFO row \($0) of the export is written" }
            .joined(separator: "\n").prefix(17_400))

    private func open(_ place: Place, _ link: StagedLink, _ setting: Setting) async throws -> Stage {
        let session = try await Demo(link: link).session
        let whereabouts = Whereabouts()
        whereabouts.tap(.chats)
        return try await Stage(
            PushedScreen(session: session, place: place, tab: .chats), of: session,
            setting, whereabouts, at: place)
    }

    private func json(_ text: String) throws -> String {
        try String(decoding: JSONEncoder().encode(text), as: UTF8.self)
    }

    /// #83 with what it asks for, by you or by a bot.
    private func card(_ text: String, by author: String) throws -> StagedLink {
        StagedLink(answers: [
            .cardShow: """
            {"card": {"number": 83, "column": "ready", "title": "Semicolons, not commas",
                      "project": "shop", "priority": "normal", "assignee": {"bot": "developer"},
                      "description": \(try json(text)),
                      "created_at_ms": 1798100000000, "updated_at_ms": 1798109000000},
             "description_by": \(author)}
            """,
            .channelHistory: "[]", .approvalList: "[]", .runList: "[]",
        ], isWriting: false)
    }

    /// It's cut in its bubble, and the way to the rest stands in it.
    @Test func aLongMessageOfYoursIsCutInItsBubble() async throws {
        #expect(Self.log.count == 17_400)
        for setting in [Setting.dark, .light] {
            let stage = try await stage("you", Self.log, setting)
            let heard = try await stage.heard()
            let all = try #require(heard.first { $0.label == "Show all 17,400 characters" })
            #expect(all.role == "AXButton" && all.frame.height >= Space.tap)
            #expect(all.frame.minX > Space.margin + Space.l, "in the bubble")
            #expect(!heard.contains { $0.label.contains("row 390 of") }, "only as far as it's shown")
            let drawn = try stage.picture()
            #expect(drawn.has(.raised, in: all.frame, setting.scheme))
            try drawn.keep("chat-markdown-long-\(setting.name)")
        }
    }

    /// One that isn't sent yet opens too.
    @Test func aLongMessageThatIsntSentOpens() async throws {
        let link = StagedLink(answers: [
            .channelHistory: "[]", .approvalList: "[]", .runList: "[]",
        ], isWriting: false)
        let demo = try await Demo(link: link)
        link.refuse(.channelPost, "try in a moment")
        _ = await demo.store.send(Self.log, to: .lead)
        let outgoing = try #require(demo.store.chat(.lead).outgoing.first)
        let text = demo.store.longText(outgoing.id.uuidString, in: .lead)
        #expect(text == LongText(words: Self.log, from: .message(isYours: true)))
        let whereabouts = Whereabouts()
        whereabouts.questions(in: demo.store).later()
        let stage = try await Stage(FirstScreen(session: demo.session, tab: .chats),
            of: demo.session, .dark, whereabouts)
        try #require(
            try await stage.heard().first { $0.label == "Show all 17,400 characters" }).press()
        #expect(
            whereabouts.open[.chats] == [.message(.lead, outgoing.id.uuidString)])
    }

    /// Your words stay yours on their page: on the bubble's ground, from
    /// margin to margin, with all of them there.
    @Test func aLongMessageOfYoursHasItsPage() async throws {
        let link = StagedLink(answers: [
            .channelHistory: """
            [{"seq": 1, "id": "m", "channel": "shop", "ts_ms": 1798109000000, "author": "you",
              "author_kind": "you", "approval": null, "text": \(try json(Self.log))}]
            """, .approvalList: "[]", .runList: "[]",
        ], isWriting: false)
        let (name, place) = ("message-yours", Place.message(.project("shop"), "m"))
        // What a chat reads as it opens, its page has.
        let demo = try await Demo(link: link)
        demo.store.show([.chat(.project("shop"))])
        await demo.session.settled()
        for setting in [Setting.dark, .light] {
            let whereabouts = Whereabouts()
            whereabouts.tap(.chats)
            let stage = try await Stage(
                PushedScreen(session: demo.session, place: place, tab: .chats),
                of: demo.session, setting, whereabouts, at: place)
            let top = try stage.picture()
            try top.keep("\(name)-\(setting.name)")
            let edge = CGRect(
                x: Space.margin + 2, y: setting.screen.height / 2, width: Space.s, height: 40)
            #expect(top.isOnly(.panel, in: edge, setting.scheme), "\(name), \(setting.name)")
            #expect(try await stage.heard().contains { $0.label.contains("row 1 of") })
            try await stage.scroll()
            let heard = try await stage.heard()
            #expect(heard.contains { $0.label.contains("row 370 of") })
            let end = try stage.picture()
            try end.keep("\(name)-end-\(setting.name)")
            end.expectBehindBar(setting, name)
            // The tabs remain on pushed pages; the last line must be clear
            // of their solid ground, rather than flush with the safe area.
            let last = try #require(heard.last { $0.label.contains("row 370 of") })
            let tabs = try #require(heard.first { $0.role == "AXTabGroup" })
            #expect(last.frame.maxY < tabs.frame.minY, "\(name), \(setting.name)")
        }
    }

    /// A bot's long text has the same page. A card it names past the cut is a
    /// link there: in its chat nobody sees it.
    @Test func aBotsLongMessageHasItsPage() async throws {
        let words = String(
            repeating: "Twelve words that go on and on until the message is long.\n\n", count: 250)
        let text = "\(words)The rest is on #86."
        #expect(words.count > 12_000)
        let link = StagedLink(answers: [
            .channelHistory: """
            [{"seq": 1, "id": "m", "channel": "shop", "ts_ms": 1798109000000, "author": "lead",
              "author_kind": "bot", "approval": null, "text": \(try json(text))}]
            """, .approvalList: "[]", .runList: "[]",
        ], isWriting: false)
        for (name, place, link) in [
            ("message-bots", Place.message(.project("shop"), "m"), link),
            ("card-asked-bots", .asked(card: 83), try card(text, by: #"{"bot": "lead"}"#)),
        ] {
            let demo = try await Demo(link: link)
            demo.store.show([.chat(.project("shop")), .card(83)])
            await demo.session.settled()
            for setting in [Setting.dark, .light] {
                let whereabouts = Whereabouts()
                whereabouts.tap(.chats)
                let stage = try await Stage(
                    PushedScreen(session: demo.session, place: place, tab: .chats),
                    of: demo.session, setting, whereabouts, at: place)
                try await stage.scroll()
                let end = try stage.picture()
                try end.keep("\(name)-end-\(setting.name)")
                end.expectBehindBar(setting, name)
                #expect(end.has(.markLink, setting.scheme), "\(name), \(setting.name)")
            }
        }
    }

    /// What a tap on a link of a chat, or of its long text, does. The tap
    /// itself can't be made here.
    @Test func aCardsNumberOpensItsCard() throws {
        let whereabouts = Whereabouts()
        whereabouts.tap(.chats)
        let opens = { (address: String) in
            OpensCards.open(try #require(URL(string: address)), on: whereabouts)
        }
        #expect(try opens("forge-card:86"))
        #expect(whereabouts.open[.chats] == [.originalCard(86)])
        #expect(try !opens("https://x.y/86"), "the system's")
        #expect(whereabouts.open[.chats] == [.originalCard(86)])
    }

    /// A card's own number is no link, in its chat or on its text's page: a
    /// tap would do nothing. Another's is one.
    @Test func aCardsOwnNumberIsNoLink() async throws {
        for (text, isLink) in [("The rest of #83.", false), ("The rest of #83 is on #86.", true)] {
            for place in [Place.asked(card: 83), .message(.card(83), "m")] {
                // Not lead's: its hue is a link's color.
                let link = try card(text, by: #"{"bot": "developer"}"#)
                link.answer(.channelHistory, """
                    [{"seq": 1, "id": "m", "channel": "#83", "ts_ms": 1798109000000,
                      "author": "developer", "author_kind": "bot", "approval": null,
                      "text": \(try json(text))}]
                    """)
                let demo = try await Demo(link: link)
                // What a card reads as it opens, its pages have.
                demo.store.show([.chat(.card(83)), .card(83)])
                await demo.session.settled()
                let whereabouts = Whereabouts()
                whereabouts.tap(.chats)
                let stage = try await Stage(
                    PushedScreen(session: demo.session, place: place, tab: .chats),
                    of: demo.session, .dark, whereabouts, at: place)
                #expect(try await stage.heard().contains { $0.label.contains("The rest of #83") })
                #expect(try stage.picture().has(.markLink, .dark) == isLink, "\(place): \(text)")
            }
        }
    }

    /// Of a text that names two cards, only the other one's is a link on a
    /// card. A project's chat has both.
    @Test func aTextLinksTheCardsYouArentOn() async throws {
        let demo = try await Demo(link: try card("", by: #""you""#))
        let markup = Markup("The rest of #83 is on #86.")
        guard case .line(let line)? = markup.blocks.first else {
            Issue.record("no line")
            return
        }
        for (talk, links) in [
            (Talk.card(83), ["forge-card:86"]), (.card(86), ["forge-card:83"]),
            (.project("shop"), ["forge-card:83", "forge-card:86"]),
        ] {
            let ink = Ink(
                markup: markup, cards: demo.store.linkedCards(in: talk),
                measures: Measures(.large), scheme: .dark)
            #expect(
                ink.words(of: line).runs.compactMap(\.link).map(\.absoluteString) == links,
                "\(talk)")
        }
    }

    /// With the Mac away the page has the line that says so, over a text
    /// that's still whole.
    @Test func aLongTextStaysWithTheMacAway() async throws {
        for (name, author) in [("yours", #""you""#), ("bots", #"{"bot": "lead"}"#)] {
            let link = try card(Self.log, by: author)
            let demo = try await Demo(link: link)
            demo.store.show([.card(83)])
            await demo.session.settled()
            link.lose(.macAway)
            try await until { demo.session.reach != nil }
            let head = try #require(demo.session.reach).head
            for setting in [Setting.dark, .light] {
                let whereabouts = Whereabouts()
                whereabouts.tap(.chats)
                let stage = try await Stage(
                    PushedScreen(session: demo.session, place: .asked(card: 83), tab: .chats),
                    of: demo.session, setting, whereabouts, at: .asked(card: 83))
                let heard = try await stage.heard()
                let says = "\(name), \(setting.name)"
                #expect(heard.contains { $0.label.hasPrefix(head) }, "\(says)")
                #expect(heard.contains { $0.label.contains("row 1 of") }, "\(says)")
                try stage.picture().keep("card-asked-\(name)-away-\(setting.name)")
                try await stage.scroll()
                #expect(
                    try await stage.heard().contains { $0.label.contains("row 373 of") }, "\(says)")
                try stage.picture().keep("card-asked-\(name)-away-end-\(setting.name)")
            }
        }
    }

    @Test func aWorkPageShowsTheWholeRequestWhoeverWroteIt() async throws {
        for author in [#""you""#, #"{"bot": "lead"}"#] {
            let demo = try await Demo(link: try card(Self.log, by: author))
            let whereabouts = Whereabouts()
            let stage = try await Stage(
                PushedScreen(session: demo.session, place: .card(83), tab: .chats),
                of: demo.session, .dark, whereabouts, at: .card(83))
            let first = try await stage.heard()
            #expect(first.contains { $0.label.contains("row 1 of") }, "\(author)")
            try await stage.scroll()
            let cut = try await stage.heard()
            #expect(!cut.contains { $0.label.contains("row 373 of") }, "the work page cuts the request")
            #expect(cut.contains { $0.role == "AXTextField" })
            let all = try #require(cut.first { $0.label == "Show all 17,400 characters" })
            #expect(all.role == "AXButton" && all.frame.height >= Space.tap)
            all.press()
            #expect(whereabouts.open[.chats] == [.asked(card: 83)])
            let whole = try await Stage(
                PushedScreen(session: demo.session, place: .asked(card: 83), tab: .chats),
                of: demo.session, .dark, whereabouts, at: .asked(card: 83))
            try await whole.scroll()
            let heard = try await whole.heard()
            #expect(heard.contains { $0.label.contains("row 373 of") }, "\(author)")
            #expect(heard.contains { $0.role == "AXTextField" })
        }
    }

    // MARK: Where else Markdown stands

    private static let instructions = """
        ## How we work
        Amounts are in **cents**, never in `float`.

        - A file for bookkeeping has semicolons
        - Run the tests before you say it's done:
          ```sh
          cargo test --workspace
          ```

        See [the guide](https://docs.example.com/guide).
        """

    @Test func instructionsAndDescriptionsAreDrawnAsMarkdown() async throws {
        let description =
            "Writes the **code** and its tests, runs `cargo test`, and follows "
            + "[the guide](https://docs.example.com/guide)."
        let link = StagedLink(answers: [
            .botList: """
            [{"id": "developer", "name": "developer", "description": \(try json(description)),
              "face": {"shape": 3, "hue": 4}, "status": "idle", "run": null, "notes": 0}]
            """
        ])
        let demo = try await Demo(link: link)
        var project = try #require(demo.store.project("shop"))
        project.about = Self.instructions
        for setting in [Setting.dark, .light] {
            let about = ScrollView {
                About(project: project, leader: demo.store.leader).padding(Space.margin)
            }
            let whereabouts = Whereabouts()
            whereabouts.tap(.chats)
            let instructions = try await Stage(
                about, of: demo.session, setting, whereabouts, at: .quiet)
            let drawn = try instructions.picture()
            #expect(drawn.has(.markLink, setting.scheme) && drawn.has(.panel, setting.scheme))
            try drawn.keep("project-about-markdown-\(setting.name)")
            let bot = try await Stage(
                PushedScreen(session: demo.session, place: .bot("developer"), tab: .chats),
                of: demo.session, setting, Whereabouts(), at: .bot("developer"))
            #expect(try await bot.heard().contains { $0.label.contains("Writes the code and its") })
            let page = try bot.picture()
            // The selected timeline's purpose is one plain sentence, not
            // the removed bot page's full Markdown description.
            #expect(!page.has(.markLink, setting.scheme), "\(setting.name)")
            try page.keep("bot-purpose-\(setting.name)")
        }
    }

    @Test func aCardsTextOfYoursIsDrawnAsMarkdown() async throws {
        for setting in [Setting.dark, .light] {
            let stage = try await open(.card(83), try card(Self.mine, by: #""you""#), setting)
            let drawn = try stage.picture()
            #expect(drawn.has(.panel, setting.scheme) && drawn.has(.raised, setting.scheme))
            try drawn.keep("card-markdown-\(setting.name)")
            try await stage.scroll()
            try stage.picture().keep("card-markdown-end-\(setting.name)")
        }
    }

    @Test func aLineWithABareAddressHasRoomForIt() async throws {
        let heard = try await stage("you", "https://x.y/a", .dark).heard()
        let line = try #require(heard.first { $0.label.contains("https://x.y/a") && $0.frame.width < 300 })
        #expect(line.frame.height >= Space.tap, "\(line.frame)")
    }

    /// The question has the whole address, however long.
    @Test func theQuestionHasTheWholeAddress() throws {
        let address = "https://docs.example.com/" + String(repeating: "a", count: 500) + "?b=c#d"
        let url = try #require(URL(string: address))
        #expect(AsksToOpen.question(url) == "Open \(address)?")
        #expect(AsksToOpen.shown(url).replacing("\u{200B}", with: "") == "Open \(address)?")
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
