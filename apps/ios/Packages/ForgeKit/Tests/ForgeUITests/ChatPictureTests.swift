import ForgeWire
import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// The chats and the cards, drawn as `Pictures` draws the tabs.
@MainActor
@Suite(.serialized) struct ChatPictures {
    @Test(arguments: [
        ("card-86", .card(86), [Paint.botTeal, .good, .codeName, .codeString, .codeNumber]),
        ("factory-chat", .factorysChat, [.botSky, .markLink]),
        ("project-chat", .chat("shop"), [.botSky, .markLink]),
        ("card", .card(83), [.botLime, .good]), ("card-asks", .card(85), [.botRose]),
        ("card-waiting", .card(88), [.botSky]), ("bot-old", .old("tester"), []),
    ] as [(String, Place, [Paint])])
    func eachIsDrawnInItsColors(name: String, place: Place, paints: [Paint]) async throws {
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

    /// It opens at the newest line, and what waits elsewhere isn't in it: the
    /// Waiting tab has that.
    @Test func aChatEndsWithItsNewestLine() async throws {
        let demo = try await Demo()
        for setting in Setting.drawn {
            let heard = try await stage(.factorysChat, demo.session, setting).heard()
            let last = try #require(heard.last { $0.label.contains("Shall I make it?") })
            let prompt = try #require(heard.first { $0.role == "AXTextField" })
            #expect(last.frame.maxY < prompt.frame.minY, "\(setting.name)")
            #expect(!heard.contains { $0.label.contains("for you") && $0.label.contains("wait for") })
            #expect(!heard.contains { $0.label == "To the newest message" })
        }
        let heard = try await stage(.card(86), demo.session).heard()
        for label in ["mobile, 10:42", "working, 2 minutes"] {
            #expect(heard.contains { $0.label.contains(label) }, "\(label)")
        }
        #expect(!heard.contains { $0.label.contains("read 3 files") }, "how it works is the Mac's")
        #expect(heard.contains { $0.role == "AXButton" && $0.label == "Stop mobile" })
        // The caret isn't heard.
        let written = heard.first { $0.label.contains("again to check both") }?.label ?? ""
        #expect(
            !written.isEmpty && !written.contains("\u{FFFC}"),
            "\(heard.map(\.label).debugDescription)")
        #expect(!heard.contains { $0.label.contains("`") }, "no mark of Markdown's is heard")
    }

    @Test func aCardsHeadStaysAndTheAskStandsWhereItArose() async throws {
        let demo = try await Demo()
        let going = try await stage(.card(83), demo.session).heard()
        let head = "Semicolons, not commas, In progress, backend-developer, then #88 and #91 start"
        // Who answers is in the bar. Right under it the card's head, on its
        // panel.
        let its = try #require(going.first { $0.label == head }).frame
        #expect(its.minY == Stage.bar + Space.s, "\(its)")

        let heard = try await stage(.card(85), demo.session).heard()
        #expect(heard.contains { $0.label == "tester asks to run cargo test --workspace --locked" })
        #expect(heard.contains { $0.role == "AXTextField" && $0.label == "Write to tester" })
        #expect(!heard.contains { $0.label.contains("working") }, "the notice says it")

        // One nothing works on opens at what it asks for.
        let waiting = try await stage(.card(88), demo.session).heard()
        #expect(
            waiting.contains { $0.label == "Tax rates for 2026, Ready, backend-developer, waits for #83" })
        #expect(waiting.contains { $0.label == "What the card asks for, written by lead" })
        #expect(!waiting.contains { $0.label.hasPrefix("lead, ") }, "it's no message of lead's")
        #expect(waiting.contains { $0.role == "AXTextField" && $0.label == "Leave a note" })
    }

    /// What waits is a card where it arose: Forge's sentence, and one button
    /// that opens the ask's page. It's answered there only.
    @Test func anAskInAChatOpensItsPageAndAnswersNothing() async throws {
        let demo = try await Demo()
        let what = "tester asks to run cargo test --workspace --locked"
        for (place, setting) in [(Place.card(85), Setting.dark), (.chat("shop"), .light)] {
            let whereabouts = Whereabouts()
            let stage = try await stage(place, demo.session, setting, whereabouts)
            let heard = try await stage.heard()
            let said = try #require(heard.first { $0.label == what })
            #expect(said.role != "AXButton")
            let opens = heard.filter { $0.label == "Read and answer" }
            #expect(opens.count == 1 && opens.allSatisfy { $0.role == "AXButton" && $0.isOn })
            let prompt = try #require(heard.first { $0.role == "AXTextField" }).frame
            let button = try #require(opens.first).frame
            #expect(button.minY >= said.frame.maxY && button.maxY < prompt.minY)
            #expect(button.height == Space.tap)
            // Besides it only a run's Stop is under the sentence.
            let under = heard.filter {
                $0.role == "AXButton" && (said.frame.minY..<prompt.minY).contains($0.frame.minY)
            }
            #expect(under.allSatisfy { ["Read and answer", "Stop tester"].contains($0.label) }, "\(place)")
            for answer in ["Allow", "Deny", "Not yet", "Answer in words", "Seen", "Dismiss"] {
                #expect(!heard.contains { $0.label.hasPrefix(answer) }, "\(place), \(answer)")
            }
            opens.first?.press()
            #expect(whereabouts.open == [.chats: [.ask(41)]])
        }
    }

    /// docs/design/ios/card-finished.html: the question is the last thing
    /// there, and the prompt takes what's missing.
    @Test func aFinishedCardAsksWhetherItsDone() async throws {
        let demo = try await Demo(link: StagedLink(answers: StagedLink.finished, isWriting: false))
        for setting in [Setting.dark, .light, .narrow] {
            let stage = try await stage(.card(83), demo.session, setting)
            let heard = try await stage.heard()
            let asks = heard.filter { $0.label == "#83 is finished. Is it done?" }
            #expect(asks.count == 1 && asks[0].role != "AXButton", "it opens nothing before I3")
            let last = try #require(heard.last { $0.label.contains("The export writes semicolons") })
            #expect(asks.first.map { $0.frame.minY > last.frame.maxY } == true)
            #expect(heard.contains { $0.role == "AXTextField" && $0.label == "Say what's missing" })
            try stage.picture().keep("card-finished-\(setting.name)")
        }
    }

    /// The prompt and the line over it take the Mac's words, which aren't the
    /// same for work that's finished and for work that didn't come in.
    @Test(arguments: [
        (false, "Say what's missing", "Not yet"), (true, "Say what to do", "Not yet"),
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
        demo.store.chat(.card(83)).draft = (isNamed ? "@backend-developer " : "") + "Name the header row"
        let stage = try await stage(
            .card(83), demo.session, .dark.with { $0.foot = Setting.keyboard })
        try await stage.write()
        let line = "\(begins): backend-developer works on with what you write"
        var heard = try await stage.heard()
        // The Mac is asked once you've stopped for a moment.
        for _ in 0..<40 where !heard.contains(where: { $0.label == line }) {
            try await Task.sleep(for: .milliseconds(100))
            heard = try await stage.heard()
        }
        #expect(heard.contains { $0.label == line }, "\(heard.map(\.label))")
        #expect(heard.contains { $0.role == "AXTextField" && $0.label == hint })
    }

    /// What names nobody is a note where nothing goes on, and says so before
    /// you write it.
    @Test(arguments: [
        ("backlog", "Leave a note", "Leave a note"), ("ready", "Leave a note", "Leave a note"),
        ("in_progress", "Write to backend-developer", "Write to lead, or to another bot with @"),
        ("review", "Say what's missing", "Write to lead, or to another bot with @"),
        ("done", "Leave a note", "Leave a note"),
    ])
    func thePromptOfACardSaysWhoReadsIt(
        _ column: String, _ itsBot: String, _ nobodys: String
    ) async throws {
        let card = try #require(StagedLink.finished[.cardShow])
            .replacing(#""standing": "finished","#, with: "")
            .replacing("in_progress", with: column)
        for (assignee, hint) in [(#"{"bot": "backend-developer"}"#, itsBot), ("null", nobodys)] {
            let answers: [ForgeWire.Method: String] = [
                .cardShow: card.replacing(#"{"bot": "backend-developer"}"#, with: assignee),
                .approvalList: "[]", .channelHistory: "[]", .runList: "[]",
            ]
            let demo = try await Demo(link: StagedLink(answers: answers, isWriting: false))
            let heard = try await stage(.card(83), demo.session, .dark).heard()
            let prompts = heard.filter { $0.role == "AXTextField" }.map(\.label)
            #expect(prompts == [hint], "\(column), \(assignee)")
        }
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
            let stage = try await stage(.factorysChat, empty.session, setting)
            let heard = try await stage.heard().map(\.label)
            // Who answers is in the bar. Its face is the first thing here.
            #expect(heard.prefix(2) == ["lead", "Say what you want, and it proposes the work and the bots for it."])
            try stage.picture().keep("factory-chat-empty-\(setting.name)")
        }
    }

    /// Its table and its code are wider and longer than the screen, and
    /// nobody writes there.
    @Test func anOldChatIsReadOnlyAndCutsLongCode() async throws {
        let demo = try await Demo()
        for setting in Setting.all {
            let stage = try await stage(.old("tester"), demo.session, setting)
            let heard = try await stage.heard()
            #expect(!heard.contains { $0.role == "AXTextField" })
            #expect(heard.contains { $0.label == "Show all 63 lines" }, "\(setting.name)")
        }
    }

    /// It opens scrolled, so its code block passes behind the bar. Nothing
    /// covers it there: it has its whole color under the bar and behind it.
    @Test func aChatThatOpensAtItsEndRunsBehindTheBar() async throws {
        let demo = try await Demo()
        let drawn = try await stage(.old("tester"), demo.session).picture()
        try drawn.keep("old-chat-opened")
        let wide = Setting.dark.screen.width - 2 * Space.margin
        for y in [Stage.bar, Stage.bar - Space.s] {
            let edge = CGRect(x: Space.margin, y: y, width: wide, height: Space.s)
            #expect(drawn.has(.panel, in: edge), "at \(y)")
        }
    }

    /// A chat that has only just outgrown its room, by what you sent from its
    /// project's page.
    @Test func aChatOpensAtWhatYouJustSent() async throws {
        let demo = try await Demo()
        _ = await demo.store.send("Look at the header row @backend-developer", to: .project("shop"))
        for setting in [Setting.dark, .light, .narrow] {
            let heard = try await stage(.chat("shop"), demo.session, setting).heard()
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
        let stage = try await stage(.factorysChat, demo.session)
        try stage.picture().keep("chat-long-message")
        let heard = try await stage.heard()
        let count = text.count.formatted(.number.locale(Locale(identifier: "en_US")))
        #expect(heard.contains { $0.label == "Show all \(count) characters" }, "\(heard.map { $0.label.prefix(60) })")
    }

    /// Who answers stands in the bar, in the row of its buttons. One bot's
    /// name opens its page. A project's, and that of a lead the factory
    /// doesn't have, are only said.
    @Test func whoAnswersIsSaidInTheBar() async throws {
        let demo = try await Demo()
        let whereabouts = Whereabouts()
        func title(_ talk: Talk, in demo: Demo) async throws -> Stage.Heard {
            let who = ChatWho(talk, demo.store, demo.seen(), card: nil)
            let heard = try await Stage(ChatTitle(who: who), of: demo.session, .dark, whereabouts).heard()
            #expect(heard.count == 1, "\(heard.map(\.label))")
            return try #require(heard.first)
        }
        let lead = try await title(.lead, in: demo)
        #expect(lead.label == "lead, opens its page")
        lead.press()
        #expect(whereabouts.open[whereabouts.tab] == [.bot("lead")])
        let project = try await title(.project("shop"), in: demo)
        #expect(project.label == "shop" && project.role != "AXButton")
        let nameless = try await title(.lead, in: Demo(factory: "notes-app"))
        #expect(nameless.label == "Chat" && nameless.role != "AXButton")
        #expect(whereabouts.open[whereabouts.tab] == [.bot("lead")], "neither opens anything")
    }

    /// One that fits starts under the bar.
    @Test func aShortChatStartsAtTheTop() async throws {
        let demo = try await Demo()
        for setting in [Setting.dark, .light] {
            for (card, head) in [(83, "Semicolons"), (88, "Tax rates")] {
                let heard = try await stage(.card(card), demo.session, setting).heard()
                let head = try #require(heard.first { $0.label.hasPrefix(head) })
                let who = try #require(
                    heard.first { $0.label == "What the card asks for, written by lead" })
                // The head's panel ends `space-s` under it, and the chat
                // begins as far under that.
                #expect(abs(who.frame.minY - head.frame.maxY - 2 * Space.s) <= 4, "#\(card): \(who.frame)")
            }
        }
        let link = StagedLink(answers: [
            .channelHistory: """
            [{"seq": 1, "id": "m", "channel": "all", "ts_ms": 1798109000000, "author": "lead",
              "author_kind": "bot", "approval": null, "text": "One line."}]
            """, .runList: "[]",
        ], isWriting: false)
        let heard = try await stage(.factorysChat, Demo(link: link).session).heard()
        // Who answers is in the bar, so the day is first.
        let day = try #require(heard.first)
        #expect(day.label == "Today" && day.frame.minY < Stage.bar + Space.xxl, "\(day)")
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
                {"seq": \(at), "id": "m\(at)", "channel": "@tester", "ts_ms": 1798109000000,
                 "author": "tester", "author_kind": "bot", "approval": null,
                 "text": "\(text)\(at == 16 ? "\\n\\nThe very last line." : "")"}
                """
        }
        let link = StagedLink(answers: [
            .channelHistory: "[\(messages.joined(separator: ","))]", .approvalList: "[]",
            .runList: "[]",
        ], isWriting: false)
        let demo = try await Demo(link: link)
        for setting in [Setting.dark, .narrow, .largest] {
            let stage = try await stage(.old("tester"), demo.session, setting)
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

    /// A reply outgrows the viewport several times while it's being written.
    /// It stays followed until a deliberate scroll; new words then leave the
    /// reader in place, and To newest resumes following subsequent words too.
    @Test(arguments: [
        (Place.factorysChat, Talk.lead, "all"),
        (.chat("shop"), .project("shop"), "shop"),
        (.card(83), .card(83), "#83"),
    ])
    func aReplyStaysFollowedWhileItsWritten(place: Place, talk: Talk, channel: String) async throws {
        let link = StagedLink(answers: [
            .channelHistory: "[]", .approvalList: "[]", .runList: "[]",
        ], isWriting: false)
        let demo = try await Demo(link: link)
        let stage = try await stage(place, demo.session)
        let chat = demo.store.chat(talk)
        var part = 0
        func writeMore() -> String {
            part += 1
            let marker = "Stream mark \(part)."
            demo.store.take(RunDelta(
                factory: "acme", run: 901, runId: "stream", reply: 0, bot: "lead", channel: channel,
                text: "\n\nStream part \(part). "
                    + String(repeating: "Words that make this reply longer. ", count: 45)
                    + "\n\n" + marker))
            return marker
        }
        func expectFollowed(_ marker: String) async throws {
            let heard = try await stage.heard()
            let last = try #require(heard.first { $0.label == marker })
            let prompt = try #require(heard.first { $0.role == "AXTextField" })
            try #require(last.frame.minY > Stage.bar && last.frame.maxY < prompt.frame.minY)
            #expect(!heard.contains { $0.label == "To the newest message" })
            let drawn = try stage.picture()
            try drawn.keep("chat-followed-\(channel)-\(part)")
            #expect(drawn.has(.text, in: last.frame), "\(last.frame)")
        }
        for _ in 0..<3 { try await expectFollowed(writeMore()) }
        try #require(chat.replies.count == 1)
        try await stage.scrollUp(by: 300)
        let before = try await stage.heard()
        let mark = try #require(before.first {
            $0.label.hasPrefix("Stream part") && $0.frame.intersects(
                CGRect(x: 0, y: Stage.bar, width: Setting.dark.screen.width, height: 300))
        })
        let latest = writeMore()
        let after = try await stage.heard()
        let stayed = try #require(after.first { $0.label == mark.label })
        #expect(abs(stayed.frame.minY - mark.frame.minY) < 1)
        try #require(after.first { $0.label == "To the newest message" }).press()
        try await expectFollowed(latest)
        try await expectFollowed(writeMore())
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
                {"seq": \(at), "id": "m\(at)", "channel": "@tester", "ts_ms": 1798109000000,
                 "author": "tester", "author_kind": "bot", "approval": null, "text": "\(text)"}
                """
        }
        let link = StagedLink(answers: [
            .channelHistory: "[\(messages.joined(separator: ","))]", .approvalList: "[]",
            .runList: "[]",
        ], isWriting: false)
        let demo = try await Demo(link: link)
        let stage = try await stage(.old("tester"), demo.session)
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
            heard.first { $0.label == "The very last line." },
            "\(setting.name), \(when): \(heard.map { ($0.label.prefix(50), $0.frame) })")
        // An old chat has nothing at its foot.
        let over = setting.screen.height - setting.foot - last.frame.maxY
        #expect(over >= Space.xxl && over < Space.xxl + Space.tap, "\(setting.name), \(when): \(over)")
        let drawn = try stage.picture()
        #expect(drawn.has(.text, in: last.frame, setting.scheme), "\(setting.name), \(when)")
        #expect(!heard.contains { $0.label == "To the newest message" }, "\(setting.name), \(when)")
    }

    // MARK: Writing

    /// A tap on a bot that's offered writes its name whole.
    @Test func aTapOnABotWritesItsName() async throws {
        let demo = try await Demo()
        demo.store.chat(.project("shop")).draft = "Look at the header row @ba"
        let stage = try await stage(.chat("shop"), demo.session)
        try #require(try await stage.heard().first { $0.label == "backend-developer" }).press()
        let heard = try await stage.heard()
        let prompt = heard.first { $0.role == "AXTextField" }
        #expect(prompt?.value == "Look at the header row @backend-developer ")
        #expect(!heard.contains { $0.role == "AXButton" && $0.label == "backend-developer" })
    }

    @Test func whatIsntSentStaysAndSaysWhy() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        link.refuse(.channelPost, "the factory acme is being loaded again; try in a moment")
        _ = await demo.store.send("Then the @backend-developer builds it.", to: .project("shop"))
        for setting in Setting.drawn {
            let stage = try await stage(.chat("shop"), demo.session, setting)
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
            let stage = try await stage(.factorysChat, demo.session, setting)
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
        ("project-mention", "Ask @", ["backend-developer", "designer"]),
        ("project-writing", "@backend-developer look at #83", ["Sending starts backend-developer"]),
        ("project-nobody", "@nobody look", ["nobody"]),
    ])
    func theLineOverThePromptSaysWhoStarts(name: String, text: String, says: [String]) async throws {
        let demo = try await Demo()
        for setting in Setting.all.map({ $0.with { $0.foot = Setting.keyboard } }) {
            demo.store.chat(.project("shop")).draft = text
            let stage = try await stage(.chat("shop"), demo.session, setting)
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
            demo.store.chat(.project("shop")).draft =
                "@backend-developer " + String(repeating: "one line of words\n", count: 12)
            let stage = try await stage(.chat("shop"), demo.session, setting)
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

    /// What's written on a bot's page goes to the factory's chat, and names
    /// the bot.
    @Test func aBotsPageIsNoChat() async throws {
        let demo = try await Demo()
        for (bot, says) in [
            ("tester", "Sending starts tester, in the factory's chat"),
            ("lead", "Sending starts lead, in the factory's chat"),
        ] {
            for setting in Setting.all.map({ $0.with { $0.foot = Setting.keyboard } }) {
                let whereabouts = Whereabouts()
                whereabouts.tap(.chats)
                whereabouts.draft = "Why does it take so long?"
                let stage = try await stage(.bot(bot), demo.session, setting, whereabouts)
                try await stage.write()
                try await Task.sleep(for: .milliseconds(400))
                let heard = try await stage.heard()
                #expect(heard.contains { $0.role == "AXTextField" && $0.label == "Write to \(bot)" })
                #expect(heard.contains { $0.label == says }, "\(heard.map(\.label))")
                #expect(!heard.contains { $0.label.contains("old chat") })
                try stage.picture().keep("bot-writing-\(bot)-\(setting.name)")
            }
        }
    }

    // MARK: Drawing

    private func stage(
        _ place: Place, _ session: Session, _ setting: Setting = .dark,
        _ whereabouts: Whereabouts = Whereabouts()
    ) async throws -> Stage {
        return try await Stage(
            PushedScreen(session: session, place: place, tab: whereabouts.tab), of: session,
            setting, whereabouts, at: place)
    }
}
