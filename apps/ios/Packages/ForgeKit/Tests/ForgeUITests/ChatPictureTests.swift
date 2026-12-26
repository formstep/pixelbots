import ForgeWire
import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// The chats, a card and a bot, drawn as `Pictures` draws the tabs.
@MainActor
@Suite(.serialized) struct ChatPictures {
    @Test(arguments: [
        ("chat", nil, [Paint.botRose, .good, .codeName, .codeString, .codeNumber]),
        ("project-chat", .chat("csv-export"), [.botSky, .markLink]),
        ("card-61", .card(61), [.botLime]), ("card-62", .card(62), [.botViolet]),
        ("card-63", .card(63), [.botSky, .botLime]), ("bot", .bot("ops"), [.botRose, .good]),
        ("bot-lead", .bot("lead"), [.botSky]), ("bot-old", .old("qa"), []),
    ] as [(String, Place?, [Paint])])
    func eachIsDrawnInItsColors(name: String, place: Place?, paints: [Paint]) async throws {
        let session = try await Demo().session
        for setting in Setting.drawn {
            let drawn = try await stage(place, session, setting).picture()
            try drawn.keep("\(name)-\(setting.name)")
            // The largest text leaves room for the last lines only.
            let all = setting.size == .large && setting.name != "375" ? paints : []
            let missing = ([.canvas, .text, .muted, .raised] + all)
                .filter { !drawn.has($0, setting.scheme) }
            #expect(missing == [], "\(name), \(setting.name)")
        }
    }

    // MARK: Reading

    /// It opens at the newest line, and under that is what waits.
    @Test func theLeadsChatEndsWithWhatWaits() async throws {
        let demo = try await Demo()
        for setting in Setting.drawn {
            let heard = try await stage(nil, demo.session, setting).heard()
            let waits = try #require(heard.first { $0.label == "4 wait for you" })
            #expect(waits.role != "AXButton", "it opens nothing before I3")
            let prompt = try #require(heard.first { $0.role == "AXTextField" })
            #expect(waits.frame.maxY < prompt.frame.minY, "\(setting.name)")
            // Nothing of the chat is under it.
            let between = heard.filter {
                $0.frame.minY >= waits.frame.maxY && $0.frame.maxY <= prompt.frame.minY
            }
            #expect(between.map(\.label).allSatisfy { $0 == "Add a picture" || $0 == "Send" })
            #expect(!heard.contains { $0.label == "To the newest message" })
        }
        let heard = try await stage(nil, demo.session).heard()
        for label in ["ops, 10:42", "read 3 files, ran 1 command", "working, 2 minutes"] {
            #expect(heard.contains { $0.label.contains(label) }, "\(label)")
        }
        #expect(heard.contains { $0.role == "AXButton" && $0.label == "Stop ops's run" })
        // The caret isn't heard.
        let written = heard.first { $0.label.contains("again to check both") }?.label ?? ""
        #expect(
            !written.isEmpty && !written.contains("\u{FFFC}"),
            "\(heard.map(\.label).debugDescription)")
        #expect(!heard.contains { $0.label.contains("`") }, "no mark of Markdown's is heard")
    }

    @Test func aCardsHeadStaysAndTheAskStandsWhereItArose() async throws {
        let demo = try await Demo()
        let heard = try await stage(.card(61), demo.session).heard()
        let head = "Export endpoint GET /orders.csv, In progress, developer, then #63 starts"
        #expect(heard.contains { $0.label == head && $0.frame.minY == Stage.bar })
        #expect(heard.contains { $0.label == "developer asks to run a command" })
        #expect(heard.contains { $0.role == "AXTextField" && $0.label == "Write to developer" })
        #expect(!heard.contains { $0.label.contains("working") }, "the notice says it")

        // One nothing works on opens at what it asks for.
        let waiting = try await stage(.card(63), demo.session).heard()
        #expect(
            waiting.contains {
                $0.label == "Document the CSV columns, Ready, developer, waits for #61"
            })
        #expect(waiting.contains { $0.label.hasPrefix("Travis, ") }, "who wrote it, and when")
        #expect(waiting.contains { $0.role == "AXTextField" && $0.label == "Leave a note" })
    }

    /// docs/design/ios/card-finished.html: the question is the last thing
    /// there, and the prompt takes what's missing.
    @Test func aFinishedCardAsksWhetherItsDone() async throws {
        let demo = try await Demo(link: StagedLink(answers: StagedLink.finished, isWriting: false))
        for setting in [Setting.dark, .light, .narrow] {
            let stage = try await stage(.card(61), demo.session, setting)
            let heard = try await stage.heard()
            let asks = heard.filter { $0.label == "#61 is finished: done?" }
            #expect(asks.count == 1 && asks[0].role != "AXButton", "it opens nothing before I3")
            let last = try #require(heard.last { $0.label.contains("The export streams") })
            #expect(asks.first.map { $0.frame.minY > last.frame.maxY } == true)
            #expect(heard.contains { $0.role == "AXTextField" && $0.label == "Say what's missing" })
            try stage.picture().keep("card-finished-\(setting.name)")
        }
    }

    /// The prompt and the line over it take the Mac's words, which aren't the
    /// same for work that's finished and for work that didn't come in.
    @Test(arguments: [
        (false, "Say what's missing", "Not done"), (true, "Say what to do", "Not yet"),
    ], [false, true])
    func aCardThatAsksSaysWhatWritingDoes(
        _ card: (isMissed: Bool, hint: String, begins: String), isNamed: Bool
    ) async throws {
        let (isMissed, hint, begins) = card
        var answers = isMissed ? StagedLink.missed : StagedLink.finished
        if isNamed {
            answers[.channelPreview] = answers[.channelPreview]?.replacing(
                #""mentioned": false"#, with: #""mentioned": true"#)
        }
        let demo = try await Demo(link: StagedLink(answers: answers, isWriting: false))
        demo.store.chat(.card(61)).draft = (isNamed ? "@developer " : "") + "Name the header row"
        let stage = try await stage(
            .card(61), demo.session, .dark.with { $0.foot = Setting.keyboard })
        try await stage.write()
        let line = "\(begins): developer works on with what you write"
        var heard = try await stage.heard()
        // The Mac is asked once you've stopped for a moment.
        for _ in 0..<40 where !heard.contains(where: { $0.label == line }) {
            try await Task.sleep(for: .milliseconds(100))
            heard = try await stage.heard()
        }
        #expect(heard.contains { $0.label == line }, "\(heard.map(\.label))")
        #expect(heard.contains { $0.role == "AXTextField" && $0.label == hint })
    }

    @Test func whatIsMissingSaysSo() async throws {
        let demo = try await Demo()
        for setting in Setting.all {
            let gone = try await stage(.card(9), demo.session, setting)
            let heard = try await gone.heard()
            #expect(heard.first?.label == "Card #9 isn't there any more.")
            #expect(!heard.contains { $0.label == "Try again" })
            try gone.picture().keep("card-gone-\(setting.name)")
            let bot = try await stage(.bot("old-bot"), demo.session, setting).heard()
            #expect(bot.first?.label == "old-bot isn't there any more.")
        }
        let link = StagedLink(answers: [
            .channelHistory: "[]", .approvalList: "[]", .runList: "[]",
        ], isWriting: false)
        let empty = try await Demo(link: link)
        for setting in Setting.all {
            let stage = try await stage(nil, empty.session, setting)
            #expect(
                try await stage.heard().first?.label
                    == "Nothing here yet. Tell Travis what you want built.")
            try stage.picture().keep("travis-empty-\(setting.name)")
        }
    }

    /// Its table and its code are wider and longer than the screen, and
    /// nobody writes there.
    @Test func anOldChatIsReadOnlyAndCutsLongCode() async throws {
        let demo = try await Demo()
        for setting in Setting.all {
            let stage = try await stage(.old("qa"), demo.session, setting)
            let heard = try await stage.heard()
            #expect(!heard.contains { $0.role == "AXTextField" })
            #expect(heard.contains { $0.label == "Show all 63 lines" }, "\(setting.name)")
        }
    }

    /// It opens scrolled, so its code block fades out under the bar.
    @Test func aChatThatOpensAtItsEndHasTheFade() async throws {
        let demo = try await Demo()
        let edge = CGRect(
            x: Space.margin, y: Stage.bar, width: Setting.dark.screen.width - 2 * Space.margin,
            height: Space.xs)
        let solid = try await stage(.old("qa"), demo.session, .dark.with { $0.isSolid = true })
        try #require(try solid.picture().has(.panel, in: edge), "no code is at the edge")
        let drawn = try await stage(.old("qa"), demo.session).picture()
        #expect(!drawn.has(.panel, in: edge))
    }

    /// A chat that has only just outgrown its room, by what you sent from its
    /// project's page.
    @Test func aChatOpensAtWhatYouJustSent() async throws {
        let demo = try await Demo()
        _ = await demo.store.send("Look at the header row @developer", to: .project("csv-export"))
        for setting in [Setting.dark, .light, .narrow] {
            let heard = try await stage(.chat("csv-export"), demo.session, setting).heard()
            let yours = try #require(heard.last { $0.label.contains("Look at the header row") })
            let prompt = try #require(heard.first { $0.role == "AXTextField" })
            #expect(yours.frame.maxY < prompt.frame.minY, "\(setting.name)")
            #expect(!heard.contains { $0.label == "To the newest message" }, "\(setting.name)")
        }
    }

    /// A message over 12,000 characters is cut, and opens whole.
    @Test func aVeryLongMessageOpensOnItsOwn() async throws {
        let text = String(repeating: "Twelve words that go on and on until the message is long. ", count: 300)
        let link = StagedLink(answers: [
            .channelHistory: """
            [{"seq": 1, "id": "m", "channel": "all", "ts_ms": 1798109000000, "author": "lead",
              "author_kind": "bot", "approval": null, "text": "\(text)"}]
            """, .approvalList: "[]", .runList: "[]",
        ], isWriting: false)
        let demo = try await Demo(link: link)
        let stage = try await stage(nil, demo.session)
        try stage.picture().keep("chat-long-message")
        let heard = try await stage.heard()
        let count = text.count.formatted(.number.locale(Locale(identifier: "en_US")))
        #expect(heard.contains { $0.label == "Show all \(count) characters" }, "\(heard.map { $0.label.prefix(60) })")
    }

    /// One that fits starts under the bar, whether a bot is at work on it or
    /// nothing has started, and what waits stands right after its last word.
    @Test func aShortChatStartsAtTheTop() async throws {
        let demo = try await Demo()
        for setting in [Setting.dark, .light] {
            for (card, head, first) in [(62, "Export button", "Travis, "), (63, "Document", "Travis, ")] {
                let heard = try await stage(.card(card), demo.session, setting).heard()
                let head = try #require(heard.first { $0.label.hasPrefix(head) })
                let who = try #require(heard.first { $0.label.hasPrefix(first) })
                #expect(abs(who.frame.minY - head.frame.maxY - Space.s) <= 4, "#\(card): \(who.frame)")
            }
        }
        let link = StagedLink(answers: [
            .channelHistory: """
            [{"seq": 1, "id": "m", "channel": "all", "ts_ms": 1798109000000, "author": "lead",
              "author_kind": "bot", "approval": null, "text": "One line."}]
            """, .runList: "[]",
        ], isWriting: false)
        let heard = try await stage(nil, Demo(link: link).session).heard()
        #expect(heard.first?.label == "Today")
        #expect(heard.first.map { $0.frame.minY < Stage.bar + Space.xxl } == true)
        // It's there from each of the two places this chat is read from.
        let last = try #require(heard.last { $0.label == "One line." })
        let waits = try #require(heard.first { $0.label == "4 wait for you" })
        // The room between two messages, and the row's own.
        let between = waits.frame.minY - last.frame.maxY
        #expect(between > 0 && between <= Space.xxl + 2 * Space.m, "\(between)")
    }

    /// Messages far higher than the screen: a list that guesses their height
    /// opened on nothing, or before its end. The last line is drawn right
    /// over the dock, and the way back down ends there too. With one long one
    /// among short ones the guess was the furthest off.
    @Test(arguments: [false, true])
    func aChatOfLongMessagesOpensAtItsLastLine(hasOneLong: Bool) async throws {
        let words = "Twelve words that go on and on until the message is long. "
        let messages = (1...16).map { at in
            let some = at.isMultiple(of: 3) ? 1 : 15 * (at % 7 + 1)
            let text = String(repeating: words, count: hasOneLong ? (at == 12 ? 200 : 1) : some)
            return """
                {"seq": \(at), "id": "m\(at)", "channel": "@qa", "ts_ms": 1798109000000,
                 "author": "qa", "author_kind": "bot", "approval": null,
                 "text": "\(text)\(at == 16 ? "\\n\\nThe very last line." : "")"}
                """
        }
        let link = StagedLink(answers: [
            .channelHistory: "[\(messages.joined(separator: ","))]", .approvalList: "[]",
            .runList: "[]",
        ], isWriting: false)
        let demo = try await Demo(link: link)
        for setting in [Setting.dark, .narrow, .largest] {
            let stage = try await stage(.old("qa"), demo.session, setting)
            try await expectAtEnd(stage, setting, "opened")
            for points in [900, 40_000] as [CGFloat] {
                try await stage.scrollUp(by: points)
                let heard = try await stage.heard()
                let isGone = !heard.contains {
                    $0.label == "The very last line." && $0.frame.minY < setting.screen.height
                }
                #expect(isGone, "\(setting.name)")
                let newest = try #require(heard.first { $0.label == "To the newest message" })
                newest.press()
                try await expectAtEnd(stage, setting, "back from \(points)")
            }
        }
    }

    /// The rows over the first ones are made as you come to them, higher or
    /// lower than was guessed: what you're reading moves as far as your
    /// finger does, and no further.
    @Test func whatYouReadStaysInItsPlaceAsYouScrollUp() async throws {
        let words = "Twelve words that go on and on until the message is long. "
        let messages = (1...30).map { at in
            let text = (0..<(at % 5 * 6 + 1)).map { part in
                "Line \(at).\(part). " + String(repeating: words, count: part % 4) + "\\n\\n- one\\n- two"
            }.joined(separator: "\\n\\n")
            return """
                {"seq": \(at), "id": "m\(at)", "channel": "@qa", "ts_ms": 1798109000000,
                 "author": "qa", "author_kind": "bot", "approval": null, "text": "\(text)"}
                """
        }
        let link = StagedLink(answers: [
            .channelHistory: "[\(messages.joined(separator: ","))]", .approvalList: "[]",
            .runList: "[]",
        ], isWriting: false)
        let demo = try await Demo(link: link)
        let stage = try await stage(.old("qa"), demo.session)
        let screen = Setting.dark.screen.height
        for step in 1...12 {
            let before = try await stage.heard().filter {
                $0.label.hasPrefix("Line ") && (Stage.bar..<screen / 2).contains($0.frame.minY)
            }
            let mark = try #require(before.first, "step \(step)")
            try await stage.scrollUp(by: 300)
            let after = try #require(try await stage.heard().first { $0.label == mark.label })
            #expect(abs(after.frame.minY - mark.frame.minY - 300) < 1, "step \(step): \(mark.label.prefix(12))")
        }
    }

    private func expectAtEnd(_ stage: Stage, _ setting: Setting, _ when: String) async throws {
        let heard = try await stage.heard()
        let last = try #require(
            heard.first { $0.label == "The very last line." }, "\(setting.name), \(when)")
        let dock = try #require(heard.first { $0.role == "AXTabGroup" }).frame.minY
        let over = dock - last.frame.maxY
        #expect(over >= Space.xxl && over < Space.xxl + Space.tap, "\(setting.name), \(when): \(over)")
        let drawn = try stage.picture()
        #expect(drawn.has(.text, in: last.frame, setting.scheme), "\(setting.name), \(when)")
        #expect(!heard.contains { $0.label == "To the newest message" }, "\(setting.name), \(when)")
    }

    // MARK: Writing

    /// A tap on a bot that's offered writes its name whole.
    @Test func aTapOnABotWritesItsName() async throws {
        let demo = try await Demo()
        let whereabouts = Whereabouts()
        whereabouts.tap(.projects)
        whereabouts.draft = "Look at the header row @de"
        let stage = try await stage(.project("csv-export"), demo.session, .dark, whereabouts)
        try #require(try await stage.heard().first { $0.label == "developer" }).press()
        let heard = try await stage.heard()
        let prompt = heard.first { $0.role == "AXTextField" }
        #expect(prompt?.value == "Look at the header row @developer ")
        #expect(!heard.contains { $0.role == "AXButton" && $0.label == "developer" })
    }

    @Test func whatIsntSentStaysAndSaysWhy() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        link.refuse(.channelPost, "the factory acme is being loaded again; try in a moment")
        _ = await demo.store.send("Then the @developer builds it.", to: .project("csv-export"))
        for setting in Setting.drawn {
            let stage = try await stage(.chat("csv-export"), demo.session, setting)
            let heard = try await stage.heard()
            let said = heard.contains {
                $0.label == "the factory acme is being loaded again; try in a moment"
            }
            #expect(said, "\(setting.name)")
            let buttons = heard.filter { ["Send again", "Delete"].contains($0.label) }
            #expect(buttons.count == 2 && buttons.allSatisfy { $0.frame.height >= Space.tap })
            #expect(buttons.allSatisfy { $0.frame.maxX <= setting.screen.width - Space.margin })
            try stage.picture().keep("chat-failed-\(setting.name)")
        }
        link.lose(.macAway)
        try await until { demo.session.reach != nil }
        _ = await demo.store.send("And one more.", to: .lead)
        for setting in Setting.drawn {
            let stage = try await stage(nil, demo.session, setting)
            let heard = try await stage.heard()
            #expect(heard.contains { $0.label == "Not sent yet" }, "\(setting.name)")
            #expect(!heard.contains { $0.label == "Send" && $0.frame.minX < setting.screen.width / 2 })
            let head = try #require(demo.session.reach).head
            #expect(heard.contains { $0.label.hasPrefix(head) && $0.frame.minY >= setting.head })
            try stage.picture().keep("chat-held-\(setting.name)")
        }
    }

    /// Over the prompt: the bots you may mean, who starts, and what came of
    /// it.
    @Test(arguments: [
        ("project-mention", "Ask @de", ["developer", "designer"]),
        ("project-writing", "@developer look at #61", ["Starts developer"]),
        ("project-nobody", "@nobody look", ["nobody"]),
    ])
    func theLineOverThePromptSaysWhoStarts(name: String, text: String, says: [String]) async throws {
        let demo = try await Demo()
        for setting in Setting.all.map({ $0.with { $0.foot = Setting.keyboard } }) {
            let whereabouts = Whereabouts()
            whereabouts.tap(.projects)
            whereabouts.draft = text
            let stage = try await stage(.project("csv-export"), demo.session, setting, whereabouts)
            try await stage.write()
            // The Mac is asked once you've stopped for a moment.
            try await Task.sleep(for: .milliseconds(400))
            let heard = try await stage.heard().map(\.label)
            for words in says {
                #expect(heard.contains { $0.localizedStandardContains(words) }, "\(name): \(heard)")
            }
            try stage.picture().keep("\(name)-\(setting.name)")
        }
    }

    /// However much you write, the line and the prompt stay between the bar
    /// and the keyboard.
    @Test func aFullPromptLeavesTheLineItsRoom() async throws {
        let demo = try await Demo()
        let settings = Setting.all + [
            .narrow, .largest.with { ($0.name, $0.size) = ("ax5", .accessibility5) },
        ]
        for setting in settings.map({ $0.with { $0.foot = 291 } }) {
            let whereabouts = Whereabouts()
            whereabouts.tap(.projects)
            whereabouts.draft = "@developer " + String(repeating: "one line of words\n", count: 12)
            let stage = try await stage(.project("csv-export"), demo.session, setting, whereabouts)
            try await stage.write()
            try await Task.sleep(for: .milliseconds(400))
            let heard = try await stage.heard()
            let line = try #require(heard.first { $0.label.contains("Sending starts") })
            let send = try #require(heard.first { $0.label == "Send" })
            let bar = setting.head + Stage.bar - Stage.statusBar
            #expect(line.frame.minY >= bar, "\(setting.name): \(line.frame)")
            #expect(send.frame.maxY <= setting.screen.height - setting.foot, "\(setting.name)")
            try stage.picture().keep("project-writing-full-\(setting.name)")
        }
    }

    /// What's written on a bot's page goes to the lead, about that bot.
    @Test func aBotsPageIsNoChat() async throws {
        let demo = try await Demo()
        let whereabouts = Whereabouts()
        whereabouts.tap(.factory)
        whereabouts.draft = "Why does it take so long?"
        let writer = Writer(demo.store, onBot: "qa")
        #expect(writer.talk == .lead)
        #expect(writer.whole("Why?") == "Why?\nfrom factory · bot qa")
        for setting in Setting.all {
            let stage = try await stage(.bot("qa"), demo.session, setting, whereabouts)
            let heard = try await stage.heard()
            #expect(heard.contains { $0.label == "Ask Travis about qa, or to change it" })
            try await stage.scroll()
            #expect(try await stage.heard().contains { $0.label == "Its old chat" })
            try stage.picture().keep("bot-writing-\(setting.name)")
        }
    }

    // MARK: Drawing

    private func stage(
        _ place: Place?, _ session: Session, _ setting: Setting = .dark,
        _ whereabouts: Whereabouts = Whereabouts()
    ) async throws -> Stage {
        guard let place else {
            return try await Stage(
                FirstScreen(session: session, tab: .lead), of: session, setting, whereabouts)
        }
        let isBot = if case .bot = place { true } else { false }
        if whereabouts.tab == .lead { whereabouts.tap(isBot ? .factory : .projects) }
        return try await Stage(
            PushedScreen(session: session, place: place, tab: whereabouts.tab), of: session,
            setting, whereabouts, at: place)
    }
}
