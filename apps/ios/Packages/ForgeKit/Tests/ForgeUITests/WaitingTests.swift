import AskSamples
import ForgeDemo
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI
@testable import ForgeWire

/// What waits for you: a list, and each ask whole on its own page
/// (docs/spec-ios.md §5.6, §6).
@MainActor
@Suite(.serialized) struct Waiting {
    /// So high that all of it is on the screen.
    private static let whole = Setting.dark.with {
        $0.name = "whole"
        $0.screen.height = 2_000
    }

    private func stage(
        _ session: Session, _ setting: Setting = .dark, _ whereabouts: Whereabouts = Whereabouts()
    ) async throws -> Stage {
        try await Stage(FirstScreen(session: session, tab: .waiting), of: session, setting, whereabouts)
    }

    /// The page a row opens. An ask is whole there, and answered nowhere else.
    private func page(
        _ id: Int, _ session: Session, _ setting: Setting = .dark, _ whereabouts: Whereabouts = Whereabouts()
    ) async throws -> Stage {
        try await Stage(
            PushedScreen(session: session, place: .ask(id), tab: .waiting), of: session, setting,
            whereabouts, at: .ask(id))
    }

    private func asking(_ asks: String...) -> StagedLink {
        StagedLink(answers: [.approvalList: "[\(asks.joined(separator: ","))]"])
    }

    private func ask(_ id: Int, by bot: String = "tester", in channel: String = "#85", _ ask: String) -> String {
        """
        {"id": \(id), "status": "pending", "run": null, "requested_by": "\(bot)", "answer": null,
         "channel": \(channel.isEmpty ? "null" : "\"\(channel)\""), "ask": \(ask),
         "created_at_ms": \(1_798_109_000_000 + id)}
        """
    }

    private func permission(_ target: String) -> String {
        """
        {"kind": "permission", "tool": "t", "reason": "check the export", "keep": {"rules": []},
         "target": \(target)}
        """
    }

    private static let question = """
        {"kind": "question", "about": "which browsers to test", "question": "Which?",
         "choices": [], "tainted": true}
        """

    /// Three rows, the oldest first, and nothing to answer with among them.
    @Test func aRowOfWaitingOpensItsAskAndAnswersNothing() async throws {
        let whereabouts = Whereabouts()
        whereabouts.tap(.waiting)
        let stage = try await stage(Demo().session, .dark, whereabouts)
        let heard = try await stage.heard()
        let tabs = try #require(heard.first { $0.role == "AXTabGroup" }).frame
        let list = heard.filter { $0.frame.maxY <= tabs.minY }
        let rows = [
            (41, "tester wants to run a command, shop · Check the file in Excel, 10:31"),
            (42, "code-reviewer finished #80. Is it done?, shop · Refund a part of an order, 10:36"),
            (43, "designer asks which button to use, checkout · Apple Pay on the web, 10:38"),
        ]
        #expect(list.map(\.label) == rows.map(\.1))
        #expect(list.allSatisfy { $0.role == "AXButton" && $0.isOn })
        for (row, (id, _)) in zip(list, rows) {
            row.press()
            #expect(whereabouts.open == [.waiting: [.ask(id)]])
            whereabouts.open = [:]
        }
    }

    /// As docs/design/ios/waiting.html has them, each on its page.
    @Test func everyAskStandsWhole() async throws {
        // Over a link that brings no answers yet.
        let session = try await Demo(link: StagedLink()).session
        let asks = [
            (41, [
                "tester wants to run a command, shop · #85 Check the file in Excel",
                "cargo test --workspace --locked", "in, ~/code/shop", "reason, check the export",
                "as, you, on your Mac", "covers, this one call", "asked, 10:31",
                "Allow once, asks for Face ID", "Deny, asks for Face ID", AskPage.cantYet,
            ]),
            (42, [
                "code-reviewer finished #80. Is it done?, shop · Refund a part of an order",
                "It reads well and its tests pass.\n\nOne note on rounding is on the card.",
                "changed, src/refund.rs +84 −3\ntests/refund.rs +41 −2",
                "done, brings it into main if cargo test passes; your files in ~/code/shop change with it",
                "asked, 10:36", "Not yet", "Say what's missing, and code-reviewer works on.",
                "Say it's done on your Mac, That brings its changes into your files.",
            ]),
            (43, [
                "designer asks which button to use, checkout · #40 Apple Pay on the web",
                "Which button goes on the cart page?", "holds, #40, until you answer", "asked, 10:38",
                "Black, as Apple's guide shows it", "White with an outline, as the other buttons",
                "Answer in words", AskPage.cantYet,
            ]),
        ]
        var heard: [Stage.Heard] = []
        for (id, whole) in asks {
            let stage = try await page(id, session, Self.whole)
            let its = try await stage.heard()
            try stage.picture().keep("ask-\(id)-whole-off")
            #expect(its.map(\.label) == whole)
            heard += its
        }
        // An answer of this version isn't sent, and never looks as if it were.
        let on = heard.filter { $0.role == "AXButton" && $0.isOn }.map(\.label)
        #expect(!on.contains { $0.hasSuffix("asks for Face ID") } && !on.contains("Answer in words"))
        #expect(on.contains("Not yet"))
        // Each is as high as a finger wants it.
        for one in heard where ["Allow once, asks for Face ID", "Deny, asks for Face ID", "Not yet"].contains(one.label) {
            #expect(one.frame.height == Space.control && one.frame.minX == Space.margin)
        }
    }

    /// Amber is for the mark and the count only, and both signed answers
    /// look alike.
    @Test func noAnswerIsPushed() async throws {
        for isOn in [false, true] {
            let stage = try await page(41, Demo(link: isOn ? DemoLink() : StagedLink()).session)
            let (drawn, heard) = (try stage.picture(), try await stage.heard())
            for label in ["Allow once, asks for Face ID", "Deny, asks for Face ID"] {
                let answer = try #require(heard.first { $0.label == label }).frame
                #expect(!drawn.has(.accentFill, in: answer) && !drawn.has(.bad, in: answer), "\(label)")
                #expect(drawn.has(.text, in: answer) == isOn, "off, it's fainter than one that's on")
            }
        }
        let whole = try await page(42, Demo().session, Self.whole)
        let notYet = try #require(try await whole.heard().first { $0.label == "Not yet" }).frame
        #expect(try whole.picture().has(.text, in: notYet))
    }

    /// Every kind there is, for looking, and that each says what it is.
    @Test func everyKindIsDrawn() async throws {
        let diff = """
            [{"kind": "gap", "line": 6, "text": ""}, {"kind": "kept", "line": 7, "text": "/orders /orders/ 301"},
             {"kind": "removed", "line": 8, "text": "let rows = orders.all()?;"},
             {"kind": "added", "line": 8, "text": "/export.html   /export/   301 and on past the end of the line"}]
            """
        let write = { (more: Int) in
            """
            {"kind": "file", "op": "write", "path": "docs/_redirects", "write": {"new": false,
             "empty": false, "added": 19, "removed": 4, "more": \(more), "diff": \(diff)}}
            """
        }
        let long = #"git -c core.hooksPath=/dev/null commit --only src/export.rs src/orders/query.rs tests/export.rs --message \"fix(export): write semicolons\nExcel reads a comma as part of the amount.\""#
        let groups: [(String, [(String, String)])] = [
            ("signed", [
                (
                    "wants to run a command",
                    permission(#"{"kind": "command", "line": "\#(long)", "asking": ["\#(long)"], "cwd": "~/code/shop"}"#)
                ),
                ("wants to write a file", permission(write(0))),
                ("wants to write a file", permission(write(12))),
                (
                    "wants to create a card, which starts work",
                    permission(
                        """
                        {"kind": "card", "project": "shop", "title": "Export the orders as Excel too",
                         "description": "Add an .xlsx download.", "labels": ["ui"],
                         "ready": {"assignee": "backend-developer", "starts": "a run of backend-developer"}}
                        """)
                ),
                (
                    "wants to call the MCP tool send",
                    permission(#"{"kind": "tool", "server": "gmail", "tool": "send", "arguments": "{\"to\": \"a@b.c\", \"subject\": \"x\"}"}"#)
                ),
            ]),
            ("others", [
                (
                    "reached its tool-call budget (150 calls)",
                    #"{"kind": "budget", "budget": "x", "reached": "its tool-call budget (150 calls)", "more": "150 more tool calls"}"#
                ),
                (
                    "workflow feature #3 waits for your OK at approve-mock, its branch at 1a2b3c4",
                    #"{"kind": "gate", "workflow": "feature", "run": 3, "step": "approve-mock", "attempt": 1, "commit": "1a2b3c4"}"#
                ),
                ("asks which browsers to test", Self.question),
                (
                    "mentioned you in shop",
                    #"{"kind": "mention", "bot": "tester", "channel": "shop", "run": 1, "text": "@you #88 needs it."}"#
                ),
                (
                    "bots/backend-developer/bot.toml changed outside Forge",
                    #"{"kind": "trust", "path": "bots/backend-developer/bot.toml", "change": "changed", "sha256": "x", "diff": \#(diff)}"#
                ),
                ("May lead read your code?", try #require(Asks.all["read_code"]?.first)),
                ("Something new waits for you", #"{"kind": "oracle"}"#),
            ]),
            // What a yes to them does, and what there is to know before it.
            ("known", [
                ("wants to move card #61, which starts work", try #require(Asks.all["move"]?.first)),
                (
                    "printed, one\ntwo",
                    Asks.done(missed: Asks.missed(
                        #"{"check": {"command": "cargo test", "ran_out_ms": 1800000, "printed": "one\ntwo"}}"#))
                ),
                (
                    "a.rs has changes of yours that aren't committed.",
                    Asks.done(branch: Asks.branch(Asks.comesIn(inTheWay: #"["a.rs"]"#)))
                ),
                (
                    "It takes no yes until there's a place to bring it.",
                    Asks.done(branch: Asks.branch(Asks.comesIn(gone: true)))
                ),
                (
                    // The server wrote these backticks.
                    "new, send (to): Sends `it`.",
                    try #require(Asks.all["mcp_tools"]?.first).replacing(
                        #""description": "x""#, with: #""description": "Sends `it`.""#)
                ),
                ("avoiding purchase", try #require(Asks.all["term"]?.first)),
            ]),
        ]
        for (name, kinds) in groups {
            let asks = kinds.enumerated().map { ask($0.offset, $0.element.1) }.joined(separator: ",")
            let session = try await Demo(link: StagedLink(answers: [.approvalList: "[\(asks)]"])).session
            let all = Self.whole.with { $0.screen.height = 2_800 }
            for setting in [
                all, all.with { ($0.name, $0.scheme) = ("whole-light", .light) },
                all.with { ($0.name, $0.screen.width) = ("whole-375", 375) },
            ] {
                for (id, (says, _)) in kinds.enumerated() {
                    let stage = try await page(id, session, setting)
                    let heard = try await stage.heard().map(\.label)
                    #expect(heard.contains { $0.contains(says) }, "\(says)")
                    try stage.picture().keep("ask-\(name)-\(id)-\(setting.name)")
                }
            }
        }
    }

    /// The mark of a line end is red, so it's no sign the bot wrote.
    @Test func whatHidesInACommandIsRed() async throws {
        for (line, isRed) in [(#"echo a\nrm -rf b"#, true), ("echo ␊ b", false)] {
            let command = #"{"kind": "command", "line": "\#(line)", "asking": [], "cwd": "/"}"#
            let stage = try await page(1, Demo(link: asking(ask(1, permission(command)))).session)
            let frame = try #require(try await stage.heard().first { $0.label.hasPrefix("echo") }).frame
            #expect(try stage.picture().has(.bad, in: frame) == isRed, "\(line)")
        }
    }

    /// Also where the value is monospaced and smaller, or has more lines.
    @Test func aFactsNameStandsOnItsValuesBaseline() async throws {
        // An H has a flat foot, and no gap between its rows.
        let facts = [
            Fact("H", "H"), Fact("H", "`H`\n`H`"), Fact("H", "H\nH", .theirs),
            Fact("H", "H\nH", .printed),
        ]
        let stage = try await Stage(Facts(facts: facts), of: Demo().session)
        let drawn = try stage.picture()
        let heard = try await stage.heard().filter { $0.label.hasPrefix("H, ") }
        try #require(heard.count == facts.count)
        let step = 1 / CGFloat(Drawn.scale)
        // Where the first line ends of what's drawn in an area.
        let foot = { (area: CGRect) in
            let isBlank = { (y: CGFloat) in
                drawn.isOnly(.canvas, in: CGRect(x: area.minX, y: y, width: area.width, height: step))
            }
            let rows = stride(from: area.minY.rounded(.down), to: area.maxY, by: step)
            let first = try #require(rows.first { !isBlank($0) })
            return try #require(rows.first { $0 > first && isBlank($0) })
        }
        for (fact, one) in zip(facts, heard) {
            let (name, value) = one.frame.divided(
                atDistance: Measures(.large).subheadline.size * Fixed.factName, from: .minXEdge)
            let apart = try foot(name) - foot(value)
            #expect(abs(apart) <= step, "\(fact.whose): \(apart) points apart")
        }
    }

    // MARK: Answering

    /// The app on the made-up factory, which takes every answer a phone gives.
    private func answering(_ id: Int) async throws -> (Demo, Stage) {
        let demo = try await Demo()
        return (demo, try await page(id, demo.session, Self.whole))
    }

    private func press(_ label: String, on stage: Stage) async throws {
        try #require(try await stage.heard().first { $0.label == label && $0.isOn }).press()
    }

    @Test func aCommandIsAllowedAndSaysWhatOnlyTheMacDoes() async throws {
        let (demo, stage) = try await answering(41)
        let heard = try await stage.heard()
        try stage.picture().keep("ask-41-whole")
        let labels = heard.map(\.label)
        #expect(!labels.contains(AskPage.cantYet))
        #expect(labels.contains("Keeping a rule or changing the command is done on your Mac."))
        try await press("Allow once, asks for Face ID", on: stage)
        try await until { demo.store.waitingAsks.first?.id == 42 }
        try await stage.settle()
        #expect(try await !stage.heard().contains { $0.label.hasPrefix("tester wants") })
        let list = try await self.stage(demo.session)
        #expect(try await !list.heard().contains { $0.label.hasPrefix("tester wants") })
        #expect(demo.session.answers.taken == 1)
    }

    @Test func aQuestionTakesAChoice() async throws {
        let (demo, stage) = try await answering(43)
        try await press("White with an outline, as the other buttons", on: stage)
        try await until { !demo.store.waitingAsks.contains { $0.id == 43 } }
        #expect(demo.session.answers.taken == 1)
    }

    /// The field takes the button's place, and the dock goes meanwhile.
    @Test func aQuestionIsAnsweredInWords() async throws {
        let whereabouts = Whereabouts()
        let demo = try await Demo()
        let stage = try await page(43, demo.session, Self.whole, whereabouts)
        try await press("Answer in words", on: stage)
        try await until { try stage.draftField().isEditable }
        // The field takes the keyboard by itself and says so here, but not on
        // a Mac whose screen is locked. The simulator shows that part.
        whereabouts.answers = 43
        try await stage.settle()
        let heard = try await stage.heard()
        try stage.picture().keep("ask-43-words")
        #expect(heard.first { $0.label == "Answer in words" }?.role != "AXButton")
        #expect(!heard.contains { $0.label.hasPrefix("Write to") })
        #expect(!heard.contains { $0.role == "AXTabGroup" })
        // Another ask's answers are off, so a slip gives none.
        let other = try await page(41, demo.session, Self.whole, whereabouts).heard()
        let allow = try #require(other.first { $0.label.hasPrefix("Allow once") })
        #expect(!allow.isOn)
        // The tabs are at the foot of the list the ask was opened from. They go
        // with the words, and come back with it.
        let list = try await self.stage(demo.session, .dark, whereabouts)
        #expect(try await !list.heard().contains { $0.role == "AXTabGroup" })
        whereabouts.answers = nil
        try await stage.settle()
        try await list.settle()
        #expect(try await list.heard().contains { $0.role == "AXTabGroup" })
    }

    @Test func whyAnAnswerWasntTakenStandsUnderThem() async throws {
        let demo = try await Demo()
        let store = demo.store
        let asks = try #require(store.asks.value)
        let words = "Your answer didn't reach your Mac. Answer again."
        let draw = { (standing: PhoneAnswers.Standing, isAway: Bool) in
            var giving = Giving()
            (giving.way, giving.standing) = (.all, standing)
            let page = AskPage(asks[0], store.place(of: asks[0]), store.leader, demo.seen().moment).on(.all)
            return try await Stage(
                AskView(
                    page: page, look: nil, talk: nil, isOn: !isAway, isAway: isAway,
                    giving: giving),
                of: demo.session)
        }
        var lost = PhoneAnswers.Standing()
        lost.problem = words
        let refused = try await draw(lost, false)
        #expect(try await refused.heard().contains { $0.label.contains(words) })
        try refused.picture().keep("ask-refused")
        // Without the Mac nobody knows yet.
        let away = try await draw(lost, true).heard()
        #expect(!away.contains { $0.label.contains(words) })
        #expect(away.contains { $0.label == "Connect to answer." })
        var changed = PhoneAnswers.Standing()
        (changed.hasChanged, changed.isResting) = (true, true)
        let rests = try await draw(changed, false).heard()
        #expect(rests.contains { $0.label == "This ask changed. Read it again." })
        #expect(rests.first { $0.label.hasPrefix("Allow once") }?.isOn == false)
        var going = PhoneAnswers.Standing()
        going.going = .deny
        let goes = try await draw(going, false)
        #expect(try await !goes.heard().contains { $0.label.hasSuffix("Face ID") && $0.isOn })
        try goes.picture().keep("ask-going")
    }

    @Test func notYetOpensTheCardToWriteOn() async throws {
        let demo = try await Demo()
        let whereabouts = Whereabouts()
        whereabouts.tap(.waiting)
        whereabouts.push(.ask(42))
        let stage = try await page(42, demo.session, Self.whole, whereabouts)
        try #require(try await stage.heard().first { $0.label == "Not yet" }).press()
        #expect(whereabouts.open[.waiting] == [.ask(42), .card(80)])
        let card = try await Stage(
            PushedScreen(session: demo.session, place: .card(80), tab: .waiting), of: demo.session,
            .dark, whereabouts, at: .card(80))
        // The tabs go while you write.
        #expect(try await !card.heard().contains { $0.role == "AXTabGroup" })
        // Only that once: coming back to it later, you read.
        #expect(!whereabouts.takesWords(for: .card(80)))
    }

    /// So that a slip answers nothing.
    @Test func everyAnswerIsOffWhileYouWriteAndWithoutTheMac() async throws {
        let isOn = { (stage: Stage) in
            try #require(try await stage.heard().first { $0.label == "Not yet" }).isOn
        }
        let link = StagedLink()
        let away = try await Demo(link: link).session
        link.lose(.macAway)
        try await until { away.reach != nil }
        #expect(try await !isOn(page(42, away, Self.whole)))
        let demo = try await Demo()
        let whereabouts = Whereabouts()
        whereabouts.tap(.waiting)
        let stage = try await page(42, demo.session, Self.whole, whereabouts)
        #expect(try await isOn(stage))
        try await press("Not yet", on: stage)
        #expect(whereabouts.open[.waiting]?.last == .card(80))
        let card = try await Stage(
            PushedScreen(session: demo.session, place: .card(80), tab: .waiting), of: demo.session,
            Self.whole, whereabouts, at: .card(80))
        try await card.write()
        // This offscreen phone stand-in has no field editor while the Mac
        // is locked. Put the person's unsent words in the same draft.
        demo.store.chat(.card(80)).draft = "The rounding still needs work"
        try await card.settle()
        #expect(!demo.store.answerInteraction.allows(.button, to: 42))
        #expect(try await !isOn(stage))
    }

    /// The next one moves up under your finger.
    @Test func whenAnAskGoesNoAnswerIsOnForAMoment() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        let isOn = { (stage: Stage) in
            try await stage.heard().first { $0.label == "Not yet" }?.isOn
        }
        #expect(try await isOn(page(42, demo.session, Self.whole)) == true)
        let wait = { (asks: [String]) in
            link.answer(.approvalList, "[\(asks.joined(separator: ","))]")
            demo.store.retry([.asks])
            await demo.session.settled()
        }
        let two = [ask(1, StagedLink.isDone), ask(2, Self.question)]
        await wait([ask(0, Self.question)] + two)
        let stage = try await page(1, demo.session, Self.whole)
        try await Task.sleep(for: .seconds(2.2))
        #expect(try await isOn(stage) == true)
        await wait(two)
        #expect(try await isOn(stage) == false)
        try await Task.sleep(for: .seconds(2.2))
        #expect(try await isOn(stage) == true)
        // One that comes moves nothing.
        await wait(two + [ask(3, Self.question)])
        #expect(try await isOn(stage) == true)
    }

    // MARK: Whose it is

    @Test func itsWordsGoOnTheCard() async throws {
        let store = try await Demo().store
        let asks = store.waitingAsks
        let tester = Writer(store, .ask(try #require(store.asker(of: asks[0]))))
        #expect(tester.talk == .card(85) && tester.about == 85 && tester.at == "on #85" && tester.isPage)
        #expect(tester.whole("Go on") == "Go on", "the card is that bot's own")
        let done = Writer(store, .ask(try #require(store.asker(of: asks[1]))))
        #expect(done.talk == .card(80) && done.place == .card(.finished, bot: "code-reviewer"))
        // Somebody else's card: it's named, or the card's own bot would get it.
        let other = Writer(store, .ask(Asker(bot: "tester", card: 83)))
        #expect(other.whole("Go on") == "@tester Go on" && other.whole("/stop") == "/stop")
        let chat = Writer(store, .ask(Asker(bot: "tester")))
        #expect(chat.talk == .lead && chat.place == .page && chat.at == "in the factory's chat")
        #expect(chat.bot == "tester" && chat.about == nil && chat.whole("Go on") == "@tester Go on")
        // Forge's own ask is nobody's to answer in words.
        var forges = asks[0]
        forges.requestedBy = "forge"
        #expect(store.asker(of: forges) == nil)
    }

    /// Without a chat to show there's nothing to open.
    @Test func anAskThatAroseNowhereOpensNothing() async throws {
        let trust = #"{"kind": "trust", "path": "a", "change": "new", "sha256": "x"}"#
        let session = try await Demo(link: asking(ask(1, by: "forge", in: "", trust))).session
        let heard = try await page(1, session).heard()
        let head = try #require(heard.first { $0.label == "a appeared outside Forge" })
        #expect(head.role != "AXButton")
    }
}
