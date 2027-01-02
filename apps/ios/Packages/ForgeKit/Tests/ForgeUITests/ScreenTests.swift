import Foundation
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI
@testable import ForgeWire

private let plain = Face(shape: 0, hue: 0)

/// A second line as it's drawn, its marks by name.
private func drawn(_ line: SecondLine?) -> String? {
    guard let line else { return nil }
    let what = [line.what?.card.map { "#\($0)" }, line.what?.title].compactMap(\.self)
    let parts = line.parts.map { part in
        switch part {
        case .words(let words): words
        case .status(let standing):
            (standing.mark.map { Symbol($0).rawValue + " " } ?? "") + standing.word
        }
    }
    return ((what.isEmpty ? [] : [what.joined(separator: " ")]) + parts).joined(separator: " · ")
}

/// What stands before a row: a face by its hue, a symbol by its name.
private func drawn(_ lead: Lead) -> String {
    switch lead {
    case .face(let look): "\(look.hue)"
    case .project: "#"
    case .symbol(let symbol, let paint): "\(symbol.rawValue) \(paint.rawValue)"
    case .none: ""
    }
}

@MainActor
@Suite struct MadeUpFactory {
    @Test func theProjectsReadAsInTheMockup() async throws {
        let demo = try await Demo()
        let (seen, store) = (demo.seen(), demo.store)
        #expect(TabMarks(store) == TabMarks(waiting: 3))
        #expect(
            store.busyProjects.map { drawn(seen.second(of: $0)) } == [
                "dot needs you · 8 cards left", "dot needs you · 2 cards left", "2 cards left",
            ])
        #expect(["shop", "checkout", "mobile till"].map(store.hasNews) == [true, false, false])
        #expect(
            store.quietProjects.map { "\($0.name): \(drawn(seen.second(ofQuiet: $0)) ?? "")" } == [
                "csv import: 18 December · Shops bring their orders from another system",
                "checkout retry: 14 December · A payment that failed is tried again",
                "new shop page: 9 December · The first page a customer sees",
                "invoice pdf: 2 December · Every order gets an invoice",
            ])
    }

    /// Each says what it works on, and what it's for only without work.
    @Test func theBotsReadAsInTheMockup() async throws {
        let demo = try await Demo()
        let (seen, bots) = (demo.seen(), demo.store.team)
        #expect(bots.map(\.id) == ["lead", "backend-developer", "mobile", "tester", "code-reviewer", "designer"])
        #expect(
            bots.map { drawn(Lead(seen.looks[$0.id])) }
                == ["sky", "lime", "teal", "rose", "orchid", "violet"])
        #expect(
            bots.map { drawn(seen.second(of: $0)) } == [
                "Talks with you, plans the work and hands it to the other bots",
                "#84 Retry a failed payment · crack failed",
                "#86 Pair on the same network · tiles working",
                "#85 Check the file in Excel · dot needs you",
                "#80 Refund a part of an order · dot finished",
                "#40 Apple Pay on the web · dot needs you",
            ])
        #expect(
            drawn(seen.second(ofChat: "all"))?.hasPrefix(
                "lead: Yes. It touches the till and the checkout") == true)
    }

    @Test func aProjectReadsAsInTheMockup() async throws {
        let demo = try await Demo()
        #expect(!demo.store.asks(in: "shop"), "its cards ask, and not its chat")
        #expect(
            drawn(demo.seen().second(ofChat: "shop"))
                == "lead: tester checks exactly that on #85.")
        let board = try #require(demo.store[board: "shop"].value)
        let columns = BoardList(board).columns
        #expect(columns.map(\.name) == ["Ready", "In progress", "Review", "Backlog", "Done"])
        #expect(columns.map(\.cards.count) == [3, 4, 1, 11, 21])
        #expect(
            columns.map { $0.folded.map(\.number) } == [
                [88, 90, 91], [83, 84, 85, 86], [80], [97, 98, 99, 101, 102], [79, 78, 77, 75, 74],
            ])
        let cards = columns.flatMap(\.folded)
        #expect(
            cards.prefix(11).map { drawn(demo.seen().lead(of: $0)) } == [
                "lime", "teal", "lime", "lime", "lime", "rose", "teal", "orchid", "violet", "violet",
                "circle-hint muted",
            ])
        #expect(
            cards.prefix(11).map { drawn(demo.seen().second(of: $0)) } == [
                "backend-developer · waits for #83", "mobile · waits for #86", "backend-developer · waits for #83",
                "backend-developer · tiles working", "backend-developer · crack failed",
                "tester · dot needs you", "mobile · tiles working", "code-reviewer · dot finished",
                "designer", "designer", "no bot yet",
            ])
        let project = try #require(demo.store.project("shop"))
        let about = About(project: project, leader: demo.store.leader)
        #expect(
            about.facts.map { "\($0.name): \($0.value)" } == [
                "bots: lead, backend-developer, mobile, tester, code-reviewer, designer",
                "in: the folder shop on your Mac",
            ])
    }

    /// docs/design/ios/bot.html: what goes on, then what waits, then what's
    /// done.
    @Test func aBotsCardsReadAsInTheMockup() async throws {
        let demo = try await Demo()
        let work = demo.store.work(of: "backend-developer")
        #expect(work.map(\.id) == ["shop", "checkout"])
        #expect(work.map(\.done) == [12, 0])
        let told = work[0].folded.map(demo.seen().told(ofBots:))
        let lines: [String] = told.map { told in
            let parts: [String?] = [told.name, drawn(told.second), told.words]
            return parts.compactMap(\.self).joined(separator: " | ")
        }
        let first: [String] = [
            "#83 Semicolons, not commas | tiles working · 5 min | The export writes semicolons now. The tests for the import are next.",
            "#84 Retry a failed payment | crack failed · 09:58 | The payment sandbox answered 503 three times. I stopped there, and nothing was charged.",
            "#88 Tax rates for 2026 | waits for #83",
            "#91 Faster search | waits for #83",
            "#101 Sort customers by name | backlog",
            "#79 Paginate GET /orders | checkmark done · yesterday 15:20",
            "#78 Export endpoint | checkmark done · yesterday 11:02",
            "#75 A receipt by mail | checkmark done · Tuesday 16:40",
            "#74 Round to the cent | checkmark done · Tuesday 11:15",
            "#73 Tax on a refund | checkmark done · Monday 16:00",
        ]
        #expect(lines == first)
        #expect(work[0].cards.count == 17)
        #expect(told[0].opens == .card(83))
        #expect(demo.store.work(of: "lead").isEmpty)
        let away = demo.seen(isAway: true).told(ofBots: work[0].cards[0])
        #expect(drawn(away.second) == "tiles working", "and no minutes")
        // Where it's at work comes first, wherever the project stands.
        #expect(demo.store.work(of: "designer").map(\.id) == ["checkout", "shop"])
    }

    /// docs/design/ios/card-text-*.html: a card of yours, one written after
    /// content from outside, and one by nobody the app knows.
    @Test func itsCardsSayWhoWroteThem() async throws {
        let store = try await Demo().store
        store.show([80, 83, 91, 97, 99].map(Need.card).reduce(into: []) { $0.insert($1) })
        try await until { [80, 83, 91, 97, 99].allSatisfy { store[card: $0].value != nil } }
        let written = [80, 83, 91, 97, 99].map { store[card: $0].value }
        #expect(
            written.map { $0?.descriptionBy }
                == [.you, .bot("lead"), .bot("lead"), .other("person"), .you])
        #expect(written.map { $0?.tainted } == [false, false, true, false, false])
        #expect(written.allSatisfy { $0?.card.description?.isEmpty == false })
    }

    @Test func activityReadsAsInTheMockup() async throws {
        let demo = try await Demo()
        let lines = { (isAway: Bool) in
            let seen = demo.seen(isAway: isAway)
            return demo.store.overview(at: seen.moment).groups.flatMap { group in
                [group.kind.rawValue]
                    + group.lines.map { line in
                        let told = seen.told(line)
                        return [drawn(told.lead), told.name, drawn(told.second)]
                            .compactMap(\.self).joined(separator: " | ")
                    }
            }
        }
        #expect(
            lines(false) == [
                "Needs a look",
                "crack bad-soft | backend-developer failed: the payment sandbox answered 503 | #84 Retry a failed payment · 09:58",
                "crack bad-soft | heal-incident is off after failing",
                "Now",
                "rose | #85 Check the file in Excel | tester · dot needs you · 13 min",
                "violet | #40 Apple Pay on the web | designer · dot needs you · 6 min",
                "lime | #83 Semicolons, not commas | backend-developer · tiles working · 5 min",
                "teal | #86 Pair on the same network | mobile · tiles working · 2 min",
                "Next",
                "sky | board-summary | lead · 17:45",
                "rose | nightly-e2e | tester · tomorrow 02:00",
                "Done lately",
                "orchid | It reads well and its tests pass. | code-reviewer · 10:36",
                "sky | Yes. It touches the till and the checkout, so I'd make it a project of its own, gift cards: designer first, backend-developer after. | lead · 10:33",
                "sky | The board has 4 cards in progress and nothing blocked. | lead · board-summary · yesterday 17:45",
                "lime | Paginated GET /orders, with 3 tests. | backend-developer · yesterday 15:20",
            ])
        #expect(lines(true)[4] == "rose | #85 Check the file in Excel | tester · dot needs you")
        #expect(demo.store.overview(at: demo.seen().moment).lookingFor == 2)
    }

    @Test func theMenuSaysWhatWaitsAndWhatsWrong() async throws {
        let demo = try await Demo()
        let factories = try #require(demo.session.factories.value)
        let under = factories.map {
            FactoryMenu.under($0, waiting: demo.session.stores[$0.id]?.waiting ?? 0)
        }
        #expect(
            under == ["3 wait for you", "1 waits for you", "not loaded: forge.toml is missing"])
        #expect(FactoryMenu.under(factories[0], waiting: 0) == nil)
        #expect(demo.session.waitsElsewhere)
    }

    @Test func theOtherFactoryIsWhole() async throws {
        let demo = try await Demo(factory: "notes-app")
        #expect(demo.store.waiting == 1)
        let writer = try #require(demo.store.bots.value?.first)
        #expect(
            drawn(demo.seen().second(of: writer)) == "@writer · dot needs you",
            "it asks in a chat of its own")
        #expect(demo.store.leader == .nobody, "it has no lead")
        #expect(demo.seen().second(ofChat: "notes-app") == nil, "nothing was said yet")
        #expect(
            demo.store.projects.value.map { $0.map { demo.seen().second(of: $0) } } == [nil],
            "no cards, no instructions, nothing that asks: one line")
    }
}

/// What a row says of states the made-up factory isn't in.
@MainActor
@Suite struct OtherStates {
    /// What asks on a card of it, or in another chat, isn't said on the row
    /// of its own.
    @Test func aProjectsChatSaysWhatAsksInIt() async throws {
        for (channel, isIts) in [
            (#""shop""#, true), (#""all""#, false), (#""@lead""#, false), ("null", false),
            (#""checkout""#, false), ("\"#84\"", false),
        ] {
            let link = StagedLink(answers: [
                .approvalList: """
                [{"id": 1, "status": "pending", "run": 9, "requested_by": "tester",
                  "channel": \(channel), "ask": {"kind": "budget"}, "created_at_ms": 0}]
                """,
                .channelHistory: """
                [{"seq": 1, "id": "m", "channel": "shop", "ts_ms": 1, "author": "you", "author_kind": "you", "text": "Go on.", "approval": null}]
                """,
            ])
            let demo = try await Demo(link: link)
            let said = drawn(demo.seen().second(ofChat: "shop"))
            #expect(said == (isIts ? "dot needs you" : "You: Go on."), "\(channel)")
        }
    }

    @Test func aProjectSaysOnlyWhatThereIs() async throws {
        let demo = try await Demo()
        var project = try #require(demo.store.projects.value?.last)
        let says = { drawn(demo.seen().second(of: project)) }
        (project.waits, project.open) = (true, 1)
        #expect(says() == "dot needs you · 1 card left")
        project.open = 0
        #expect(says() == "dot needs you", "and not what it's about")
        project.waits = false
        #expect(says() == "Customers pay in as few steps as they can")
        project.about = " \n"
        #expect(says() == nil)
        #expect(drawn(demo.seen().second(ofQuiet: project)) == "24 December")
    }

    /// apps/ios/DESIGN.md, "Bars and materials": what stands in the middle.
    @Test func aPushedScreensBarSaysWhatItIs() {
        let title = { (place: Place) in phoneBarTitle(place, store: nil) }
        let routes: [(Place, String)] = [
            (.project("shop"), "Project"), (.chat("shop"), "Project"),
            (.project("a\u{202E}b"), "Project"), (.projectResults("shop"), "Done"),
            (.next("shop"), "Next"), (.factorysChat, "Chat"), (.conversation(.lead), "Chat"),
            (.ask(41), "Chat"), (.questions, "Chat"), (.message(.lead, "1"), "Message"),
            (.card(83), "Card"), (.originalCard(83), "Card"), (.asked(card: 83), "What was asked"),
            (.quiet, "Quiet projects"), (.activity, "Bots"), (.used, "Usage & limits"),
            (.routines, "Routines"), (.routine("daily"), "Routines"), (.runs, "Bots"),
            (.bot("tester"), "Bots"), (.old("tester"), "Bots"), (.run(152), "Bots"),
        ]
        for (place, label) in routes {
            #expect(title(place) == label, "\(place)")
        }
    }

    /// The system folds a bar whose name doesn't fit: so it's given only the
    /// room there is.
    @Test func theFactorysNameStaysInItsBar() {
        // As iOS 27.3 has a phone's bar: a button begins 16 from the edge,
        // with 10 before and after what's in it.
        for wide in [CGFloat(375), 393, 402, 440] {
            #expect(16 + 20 + BarRoom.mostFactory(wide: wide) <= wide - 16)
            #expect(BarRoom.mostFactory(wide: wide) > wide * 0.7)
        }
        #expect(BarRoom.mostFactory(wide: 0) == 0)
    }

    @Test func theBarDoesntGrowWithTheText() {
        let width = { (size: DynamicTypeSize) in
            NSHostingView(
                rootView: BarTitleView(title: "mobile till").environment(\.dynamicTypeSize, size)
            ).fittingSize.width
        }
        #expect(width(.large) == width(.accessibility5))
    }

    @Test func aNarrowedNameTakesNoMoreThanItNeeds() {
        let width = { (most: CGFloat) in
            NSHostingView(
                rootView: Narrowed(width: most) {
                    FactoryLabel(name: "acme-storefront", waitsElsewhere: true)
                }
            ).fittingSize.width
        }
        let whole = width(1_000)
        #expect(whole < 200 && width(whole) == whole)
        #expect(width(90) <= 90)
    }

    /// Its card says how it stands. Outside of one, its run does, by where
    /// that is.
    @Test func aBotSaysItsStateWithAMarkAndAWord() async throws {
        let demo = try await Demo()
        var bot = try #require(demo.store.bots.value?.first)
        #expect(drawn(demo.seen().second(of: bot)) == "Talks with you, plans the work and hands it to the other bots")
        for (standing, said) in [
            (Word<Stands>.known(.queued), "circle-filled queued"),
            (.known(.working), "tiles working"), (.known(.asksYou), "dot needs you"),
            (.known(.interrupted), "stop-filled interrupted"), (.other("dreaming"), "dreaming"),
        ] {
            bot.standing = standing
            #expect(drawn(demo.seen().second(of: bot)) == said)
        }
        for (run, said) in [
            (147, "The factory's chat"), (142, "board-summary"), (152, "#86 Pair on the same network"),
        ] {
            let link = StagedLink(answers: [.runList: """
                [{"id": "r", "number": \(run), "bot": "lead", "status": "running",
                  "standing": "working", "created_at_ms": 0, "updated_at_ms": 0, "channel": "all",
                  "card": \(run == 152 ? #"86, "card_title": "Pair on the same network""# : "null"),
                  "routine": \(run == 142 ? "\"board-summary\"" : "null")}]
                """])
            (bot.standing, bot.run) = (.known(.working), run)
            let seen = try await Demo(link: link).seen()
            #expect(drawn(seen.second(of: bot)) == "\(said) · tiles working")
        }
    }

    /// What needs you comes first of all a bot works on (apps/ios/DESIGN.md,
    /// "Row").
    @Test func ofSeveralCardsABotSaysTheOneThatNeedsYou() async throws {
        let card = { (number: Int, standing: String) in
            """
            {"number": \(number), "column": "in_progress", "title": "Card", "priority": "normal",
             "project": "shop", "assignee": {"bot": "backend-developer"}, "updated_at_ms": \(number),
             "standing": "\(standing)"}
            """
        }
        // The last to say first. Of two that come alike, the newer one.
        var all = [
            ("needs_a_bot", nil), ("waits_for_cards", nil), ("stopped", nil), ("not_started", nil),
            ("interrupted", "stop-filled interrupted"), ("paused", "stop-filled paused"),
            ("waits_for_claude", "waits for Claude"), ("queued", "circle-filled queued"),
            ("coming_in", "circle-filled comes in"), ("working", "tiles working"),
            ("failed", "crack failed"), ("on_no_branch", "warning can't start"),
            ("not_starting", "crack Claude Code doesn't start"),
            ("can_go_on", "dot can go on"), ("didnt_come_in", "dot didn't come in"),
            ("finished", "dot finished"), ("asks_you", "dot needs you"),
        ].enumerated().map { (number: $0.offset + 1, standing: $0.element.0, said: $0.element.1) }
        #expect(Set(all.map(\.standing)) == Set(Stands.allCases.map(\.rawValue)))
        let link = StagedLink(answers: [.approvalList: "[]", .runList: "[]"])
        let demo = try await Demo(link: link)
        let bot = BotInfo(id: "backend-developer", name: "", description: "Builds", face: plain)
        while let last = all.last {
            let cards = all.map { card($0.number, $0.standing) }.joined(separator: ",")
            link.answer(.boardShow, #"{"columns": [{"column": "in_progress"}], "cards": [\#(cards)]}"#)
            demo.store.retry(demo.store.busyBoards)
            await demo.session.settled()
            let said = drawn(demo.seen().second(of: bot))
            #expect(said == last.said.map { "#\(last.number) Card · \($0)" } ?? "Builds")
            all.removeLast()
        }
    }

    /// DESIGN.md's table of a status: the color is in the mark, not in the
    /// word.
    @Test func onlyAStatesMarkHasItsColor() {
        let paints = { (tone: Standing.Tone) in [Paint(markOf: tone), Paint(wordOf: tone)] }
        #expect(paints(.accent) == [.attention, .text])
        #expect(paints(.good) == [.good, .muted])
        #expect(paints(.muted) == [.muted, .muted])
        #expect(paints(.bad) == [.bad, .text])
    }

    /// What failed has one mark in one color, the soft red, wherever it
    /// stands, and its words say it: the full red is left to what stopped
    /// and to a warning.
    @Test func whatFailedHasOneColorAndSaysSoInWords() {
        let failed = Standing(.failed, "failed", .bad)
        #expect(Paint(markOf: failed) == .badSoft && Paint.failed == .badSoft)
        #expect(Paint(wordOf: failed.tone) == .text, "the word is what's read")
        #expect(Paint(markOf: Standing(.stopped, "stopped", .bad)) == .bad)
        #expect(Paint(markOf: Standing(.asks, "needs you", .accent)) == .attention)
    }

    /// What forged says of it stands there, whatever its run or an ask would
    /// have one think.
    @Test func aCardStandsAsForgedSays() async throws {
        let demo = try await Demo(link: StagedLink(answers: StagedLink.missed))
        var card = CardInfo(
            number: 83, column: .known(.inProgress), title: "x", priority: .known(.normal),
            assignee: .bot("backend-developer"), updatedAtMs: 0, standing: .known(.finished),
            run: CardRun(number: 1, bot: "backend-developer", status: .known(.running)))
        #expect(drawn(demo.seen().second(of: card)) == "backend-developer · dot finished")
        card.standing = nil
        #expect(drawn(demo.seen().second(of: card)) == "backend-developer")
    }

    /// Its marks stay in the chat: the rows have only its words.
    @Test func aBotsWordsInARowHaveNoMarks() async throws {
        let link = StagedLink(answers: [
            .runList: """
            [{"id": "r", "number": 1, "bot": "backend-developer", "status": "running", "standing": "working",
              "created_at_ms": 0, "updated_at_ms": 0, "channel": "#83", "card": 83,
              "said": "## Result\\n\\nThe **export** works. See `a.rs` next."}]
            """,
            .channelHistory: """
            [{"seq": 1, "id": "m", "channel": "shop", "ts_ms": 1, "author": "lead", "author_kind": "bot",
              "text": "## Result\\n\\nThe **export** works. See `a.rs` next.", "approval": null}]
            """,
        ])
        let demo = try await Demo(link: link)
        #expect(drawn(demo.seen().second(ofChat: "shop")) == "lead: The export works.")
        let card = CardInfo(
            number: 83, column: .known(.inProgress), title: "**x**", priority: .known(.normal),
            assignee: .bot("backend-developer"), updatedAtMs: 0, standing: .known(.working),
            run: CardRun(number: 1, bot: "backend-developer", status: .known(.running)))
        let told = demo.seen().told(ofBots: card)
        #expect(told.words == "The export works. See a.rs next.")
        #expect(told.title == "**x**", "a title stands as written")
        var run = try #require(demo.store.runs.value?.first)
        (run.status, run.standing) = (.known(.completed), .known(.finished))
        run.cardTitle = "Export"
        #expect(demo.seen().told(.ended(run)).name == "The export works.")
        run.said = "```sh\ncargo test\n```"
        #expect(demo.seen().told(.ended(run)).name == "#83 Export", "it said nothing of it")
    }

    /// A run that waits for another bot's answer is one.
    @Test func aRunStandsAsForgedSays() async throws {
        let demo = try await Demo()
        var run = try #require(demo.store.runs.value?.first { $0.bot == "backend-developer" && $0.isActive })
        run.status = .known(.waiting)
        let told = demo.seen().told(.going(run))
        #expect(drawn(told.second) == "backend-developer · tiles working · 5 min")
    }

    @Test func aRunThatWasStoppedSaysSoUnderDoneLately() async throws {
        let demo = try await Demo()
        var run = try #require(demo.store.runs.value?.last)
        (run.status, run.standing) = (.known(.cancelled), .known(.stopped))
        let told = demo.seen().told(.ended(run))
        #expect(told.name == "#79 Paginate GET /orders")
        #expect(drawn(told.second) == "backend-developer · stop-filled stopped · yesterday 15:20")
        #expect(told.opens == .run(141))
    }

    /// Its routine stands on the second line only where the first doesn't
    /// name it.
    @Test func aRunNamesItsRoutineOnce() async throws {
        let demo = try await Demo()
        var run = try #require(
            demo.store.runs.value?.first { $0.routine == "board-summary" && $0.hasEnded })
        let lines = {
            let told = demo.seen().told(.ended(run))
            return [told.name, drawn(told.second) ?? ""]
        }
        #expect(
            lines() == [
                "The board has 4 cards in progress and nothing blocked.",
                "lead · board-summary · yesterday 17:45",
            ])
        for said in [nil, "```sh\ncargo test\n```", "| a | b |\n|---|---|\n| 1 | 2 |"] {
            run.said = said
            #expect(lines() == ["board-summary", "lead · yesterday 17:45"])
        }
        (run.card, run.cardTitle) = (83, "Export")
        #expect(lines() == ["#83 Export", "lead · board-summary · yesterday 17:45"])
        (run.card, run.cardTitle) = (nil, nil)
        (run.status, run.standing) = (.known(.cancelled), .known(.stopped))
        #expect(lines() == ["board-summary", "lead · stop-filled stopped · yesterday 17:45"])
    }

    @Test func aBotThatsGoneIsARingInMuted() async throws {
        let demo = try await Demo()
        var run = try #require(demo.store.runs.value?.first)
        run.bot = "ghost"
        #expect(demo.seen().told(.going(run)).lead == .symbol(.noBot, .muted))
    }

    @Test func aWorkflowsRoutineAndAnUnknownAssigneeAreShownAsSent() async throws {
        let seen = try await Demo().seen()
        let routine = RoutineInfo(name: "heal", action: .workflow("fix"), switch: .known(.on))
        let told = seen.told(.due(routine, atMs: seen.moment.ms))
        #expect(drawn(told.second) == "workflow fix · 10:44")
        #expect(told.lead == .none, "a workflow has no face")
        var card = CardInfo(
            number: 1, column: .known(.ready), title: "x", priority: .known(.normal),
            updatedAtMs: 0)
        for (assignee, lead, said) in [
            (Actor.you, "circle-hint muted", "you"), (.forge, "circle-hint muted", "Pixelbots"),
            (.other("robot"), "circle-hint muted", "robot"), (.bot("ghost"), "circle-hint muted", "ghost"),
        ] {
            card.assignee = assignee
            #expect(drawn(seen.lead(of: card)) == lead)
            #expect(drawn(seen.second(of: card)) == said)
        }
    }

    @Test func aTapOnTheTabInFrontGoesToItsFirstScreenAndThenToItsTop() {
        let whereabouts = Whereabouts()
        #expect(whereabouts.tab == .chats, "the app opens on its conversations")
        whereabouts.push(.project("shop"))
        whereabouts.tap(.bots)
        whereabouts.push(.card(62))
        #expect(whereabouts.tab == .bots)
        #expect(
            whereabouts.open == [.chats: [.project("shop")], .bots: [.card(62)]],
            "each tab keeps its place")
        whereabouts.tap(.bots)
        #expect(whereabouts.open[.bots] == [])
        #expect(whereabouts.toTop == [:], "where it was left")
        whereabouts.tap(.bots)
        #expect(whereabouts.toTop == [.bots: 1])
        #expect(whereabouts.open[.chats] == [.project("shop")])
        whereabouts.show("acme")
        #expect(whereabouts.open == [:])
    }

    @Test func whatIsWrittenFollowsYouBetweenTheTabsAndStaysWithItsFactory() {
        let whereabouts = Whereabouts()
        whereabouts.draft = "@ops"
        whereabouts.show("acme")
        #expect(whereabouts.draft == "@ops", "written before the first factory came")
        whereabouts.tap(.bots)
        whereabouts.push(.card(62))
        #expect(whereabouts.draft == "@ops")
        whereabouts.show("notes-app")
        #expect(whereabouts.draft == "")
        whereabouts.draft = "@writer"
        whereabouts.show("acme")
        #expect(whereabouts.draft == "@ops")
        whereabouts.show("notes-app")
        #expect(whereabouts.draft == "@writer")
    }

    /// apps/ios/DESIGN.md, "Prompt": what it says is where it goes.
    @Test func thePromptSaysWhomItWritesTo() async throws {
        let store = try await Demo().store
        let hint = try #require(Hint(store.leader, bots: store.bots.value))
        #expect(hint.shown(isLarge: false) == "Write to lead · @ another bot")
        #expect(hint.shown(isLarge: true) == "Write to lead")
        #expect(hint.spoken == "Write to lead, or to another bot with @")
        let shown = { (hint: Hint) in [false, true].map(hint.shown) }
        #expect(shown(.project("shop")) == ["Write to shop · @ a bot", "Write to shop"])
        #expect(shown(.about("tester", card: 85)) == ["Write to tester about #85", "Write to tester"])
        #expect(Hint.project("shop").spoken == "Write to the project shop, or to a bot with @")
        let before = try #require(Hint(.unknown, bots: nil), "until its name is read")
        #expect(before.shown(isLarge: true) == "Write to the lead")
        #expect(Hint(.nobody, bots: store.bots.value) == .nameABot)
        #expect(Hint(.nobody, bots: []) == nil, "nobody would get it")
    }

    /// What's written on a bot's page names it, once.
    @Test func aBotsPageWritesToThatBot() async throws {
        let store = try await Demo().store
        let writer = Writer(store, .bot("tester"))
        #expect(writer.talk == .lead && writer.place == .page && writer.isPage)
        #expect(writer.at == "in the factory's chat")
        #expect(writer.whole("Why?") == "@tester Why?")
        #expect(writer.whole("Why, @tester?") == "Why, @tester?")
        #expect(writer.whole("As @tester-two did") == "As @tester-two did", "you named another bot")
        #expect(writer.whole("me@tester.com") == "@tester me@tester.com", "that's no bot")
        #expect(writer.whole("!ls") == "!ls", "the Mac wouldn't take it as words")
        #expect(Writer(store, .page(from: "from factory")).whole("Why?") == "Why?\nfrom factory")
        #expect(Writer(store).bot == nil && Writer(store).whole("Why?") == "Why?")
        let project = Writer(store, .project("shop"))
        #expect(project.talk == .project("shop") && project.place == .project && project.isPage)
        #expect(project.at == "in the chat" && project.whole("Why?") == "Why?")
        #expect(!Writer(store, .chat(.lead, .factorysChat)).isPage)
    }

    @Test func thePromptGrowsToSixLinesOrAsFarAsTheBar() {
        let lines = { (room: CGFloat, size: DynamicTypeSize) in
            Prompt.lines(in: room, Measures(size), isStacked: size.isAccessibilitySize)
        }
        #expect(lines(.infinity, .large) == 6)
        #expect(lines(424, .large) == 6)
        // 50 around the words, so four lines of 22 need 138.
        #expect(lines(138, .large) == 4 && lines(137, .large) == 3)
        #expect(lines(402, .accessibility3) == 6 && lines(330, .accessibility3) == 4)
        #expect(lines(10, .large) == 1)
    }

    /// Where on the prompt a drag may start is the system's hit testing,
    /// which a Mac's test can't reach: it's tried in the Simulator.
    @Test func onlyADragDownClosesTheKeyboard() {
        let closes = { (across: CGFloat, down: CGFloat) in
            Prompt.closesKeyboard(CGSize(width: across, height: down))
        }
        #expect(closes(0, 10) && closes(-9, 10))
        #expect(!closes(0, -10) && !closes(10, 0) && !closes(-10, 10))
    }
}

/// A line may break before `/export` and not after its slash.
@Test func aSlashHoldsToTheWordItStarts() {
    let line = "The docs site shows a 404 on /export. Find out why."
    /// Where a line `width` wide ends, as the system breaks it.
    let breaks = { (text: String, width: Double) -> String in
        let set = NSAttributedString(
            string: text, attributes: [.font: NSFont.systemFont(ofSize: 17)])
        let count = CTTypesetterSuggestLineBreak(CTTypesetterCreateWithAttributedString(set), 0, width)
        return String(text.utf16.prefix(count)) ?? ""
    }
    let widths = stride(from: 100.0, to: 400, by: 1)
    #expect(widths.contains { breaks(line, $0).hasSuffix("/") }, "else this shows nothing")
    #expect(!widths.contains { breaks(held(line), $0).hasSuffix("/\u{2060}") })
    #expect(!widths.contains { breaks(held(line), $0).hasSuffix("/") })
    #expect(held("GET /a/b (/c) d/e") == "GET /\u{2060}a/b (/\u{2060}c) d/e")
}

/// A bot, a routine or a message can be named by anyone: whatever hides or
/// turns text in one is marked in every line that says it.
@MainActor
@Test func noLineOfAFactoryHidesAnything() async throws {
    let seen = try await Demo().seen()
    let bad = "a\u{202E}b"
    let bot = BotInfo(id: bad, name: bad, description: bad, face: plain)
    let project = ProjectInfo(
        name: bad, about: bad, bots: [bad], answers: nil, open: 0, waits: false, lastAtMs: 0,
        quiet: false, folder: bad, main: false)
    let card = CardInfo(
        number: 1, column: .known(.ready), title: bad, priority: .known(.normal),
        updatedAtMs: 0)
    var run = RunSummary(
        number: 1, bot: bad, channel: bad, status: .known(.failed), standing: .known(.failed),
        createdAtMs: 0, updatedAtMs: 0, error: bad)
    let nameless = run
    run.asked = bad
    let asked = run
    run.routine = bad
    let started = run
    run.status = .known(.completed)
    run.said = bad
    let routine = { (action: RoutineAction) in
        RoutineInfo(name: bad, action: action, switch: .known(.on))
    }
    let lines: [Overview.Line] = [
        .failed(nameless), .going(nameless), .going(asked), .going(started), .ended(started),
        .ended(run), .tripped(routine(.bot(bad))), .due(routine(.bot(bad)), atMs: 0),
        .due(routine(.workflow(bad)), atMs: 0), .due(routine(.other(bad)), atMs: 0),
    ]
    let told = lines.map(seen.told).flatMap { [$0.title, $0.second?.spoken].compactMap(\.self) }
    let others = [
        seen.second(of: bot), seen.second(of: project), seen.second(ofQuiet: project),
        seen.second(of: BotInfo(id: "x", name: "x", description: "x", face: plain, standing: .other(bad))),
    ]
    let about = About(project: project, leader: .bot(bot)).facts.map(\.value)
    let title = [inALine(card.title), Leader.bot(bot).called ?? ""]
    for words in told + others.map({ $0?.spoken ?? "" }) + about + title + [project.words] {
        #expect(words.contains("a⟨U+202E⟩b") && !words.unicodeScalars.contains("\u{202E}"))
    }
}
