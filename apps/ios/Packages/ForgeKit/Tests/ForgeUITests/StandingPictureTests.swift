import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI
@testable import ForgeWire

/// How bots and cards stand, drawn in the states the made-up factory isn't
/// in.
extension Pictures {
    /// docs/design/ios/bots-states.html: each bot by what it works on, in
    /// every state there is.
    @Test func theBotsInEveryState() async throws {
        // As docs/design/ios/bots-states.html has them.
        let faces = [
            "lead": (9, 0), "developer": (3, 4), "mobile": (10, 2), "qa": (5, 3), "reviewer": (2, 5),
            "designer": (4, 1), "writer": (8, 7), "support": (11, 10), "retro-bot": (6, 9),
        ]
        let bot = { (id: String, does: String, standing: String?, run: Int?) in
            let (shape, hue) = faces[id] ?? (0, 0)
            return """
            {"id": "\(id)", "name": "\(id)", "description": "\(does)",
             "face": {"shape": \(shape), "hue": \(hue)}, "standing": \(standing.map { "\"\($0)\"" } ?? "null"),
             "run": \(run.map { "\($0)" } ?? "null"), "notes": 0}
            """
        }
        let bots = [
            bot("lead", "Plans the work and writes the cards", nil, nil),
            bot("developer", "Writes the code", "working", 1), bot("mobile", "Builds it", "queued", 2),
            bot("qa", "Tests it", "asks_you", 3), bot("reviewer", "Reads it", "interrupted", nil),
            bot("designer", "Draws it", "waits_for_claude", 40),
            bot("writer", "Writes the docs", "working", 4), bot("support", "Helps", nil, nil),
            bot("retro-bot", "Looks back after finished work", nil, nil),
        ]
        let cards = [
            Self.card(83, "Semicolons, not commas", "developer", "working"),
            Self.card(86, "Pair on the same network", "mobile", "queued"),
            Self.card(80, "Refund a part of an order", "reviewer", "interrupted"),
            Self.card(40, "Apple Pay on the web", "designer", "waits_for_claude"),
            Self.card(84, "Retry a failed payment", "support", "failed"),
        ]
        let run = { (number: Int, bot: String, standing: String, more: String) in
            """
            {"id": "r\(number)", "number": \(number), "bot": "\(bot)", "status": "running",
             "standing": "\(standing)", "channel": "all",
             "created_at_ms": 1798109000000, "updated_at_ms": 1798109000000, \(more)}
            """
        }
        let runs = [
            run(1, "developer", "working", "\"card\": 83"), run(2, "mobile", "queued", "\"card\": 86"),
            run(3, "qa", "asks_you", "\"card\": null"),
            run(4, "writer", "working", "\"routine\": \"nightly-notes\""),
            run(40, "designer", "waits_for_claude", "\"card\": 40"),
        ]
        let link = StagedLink(answers: [
            .botList: "[\(bots.joined(separator: ","))]", .runList: "[\(runs.joined(separator: ","))]",
            .boardShow: """
            {"columns": [{"column": "in_progress"}], "cards": [\(cards.joined(separator: ","))]}
            """, .channelHistory: "[]",
            .projectList: Self.oneProject,
        ])
        let session = try await Demo(link: link).session
        let whole = Setting.dark.with { ($0.name, $0.screen.height) = ("whole", 1_200) }
        for setting in Setting.drawn + [whole] {
            let stage = try await stage(.chats, session, setting)
            let heard = try await stage.heard()
            if setting.name == whole.name {
                let bots = try #require(heard.first { $0.label == "Bots" }).frame.maxY
                let said = heard.filter { $0.frame.minY >= bots && $0.frame.minX == Space.margin }
                #expect(
                    said.map(\.label) == [
                        "developer, card 83, Semicolons, not commas, working",
                        "mobile, card 86, Pair on the same network, queued",
                        "qa, The factory's chat, needs you",
                        "reviewer, card 80, Refund a part of an order, interrupted",
                        "designer, card 40, Apple Pay on the web, waits for Claude",
                        "writer, nightly-notes, working",
                        "support, card 84, Retry a failed payment, failed",
                        "retro-bot, Looks back after finished work",
                    ])
            }
            try stage.picture().keep("bots-states-\(setting.name)")
        }
    }

    /// Each that the made-up factory has no card in, on its project's page
    /// and on its bot's: in the order of what goes on, then what waits.
    @Test func aCardInTheStatesTheFactoryIsntIn() async throws {
        let ran = #", "run": {"number": 151, "bot": "developer", "status": "completed"}"#
        let cards = [
            Self.card(70, "Export the orders", "developer", "can_go_on", more: ran),
            Self.card(
                71, "Tax rates", "developer", "coming_in",
                more: ran + #", "coming": {"now": {"checking": "cargo test"}}"#),
            Self.card(
                72, "Faster search", "developer", "coming_in",
                more: ran + #", "coming": {"now": {"after": 71}}"#),
            Self.card(73, "Print a receipt", "developer", "not_starting"),
            Self.card(74, "Gift cards", "developer", "didnt_come_in"),
            Self.card(75, "Opening hours", "developer", "on_no_branch", more: ran),
            Self.card(76, "Two tills", "developer", "waits_for_cards", more: #", "waits_for": [75]"#),
            Self.card(77, "Dark mode", nil, "needs_a_bot"),
        ]
        let link = StagedLink(answers: [
            .boardShow: """
            {"columns": [{"column": "in_progress"}], "cards": [\(cards.joined(separator: ","))]}
            """, .projectList: Self.oneProject,
        ])
        let session = try await Demo(link: link).session
        let rows = { (heard: [Stage.Heard]) in
            heard.filter { $0.role == "AXButton" && $0.frame.minX == Space.margin }.map(\.label)
        }
        for setting in Setting.drawn {
            let project = try await stage(.shop, session, setting)
            let onBoard = try await rows(project.heard())
            try project.picture().keep("project-states-\(setting.name)")
            let bot = try await stage(
                Scene(name: "bot-states", tab: .chats, place: .bot("developer")), session, setting)
            let onBots = try await rows(bot.heard())
            try bot.picture().keep("bot-states-\(setting.name)")
            guard setting.size == .large else { continue }
            #expect(
                onBoard.prefix(8) == [
                    "Export the orders, developer, can go on",
                    "Tax rates, developer, comes in",
                    "Faster search, developer, comes in after #71",
                    "Print a receipt, developer, Claude Code doesn't start",
                    "Gift cards, developer, didn't come in",
                    "Opening hours, developer, can't start",
                    "Two tills, developer, waits for #75", "Dark mode, no bot yet",
                ], "\(setting.name)")
            // A time follows only what the last run's time belongs to.
            #expect(
                onBots == [
                    "Export the orders, can go on, 5 min", "Tax rates, comes in",
                    "Faster search, comes in after #71",
                    "Print a receipt, Claude Code doesn't start", "Gift cards, didn't come in",
                    "Opening hours, can't start", "Two tills, waits for #75",
                ], "\(setting.name)")
        }
    }

    /// However long a card's title, how it stands is never cut.
    @Test func whatABotWorksOnGivesWayToHowItStands() throws {
        let line = SecondLineView(
            line: SecondLine(
                .status(.asksYou),
                what: .init(card: 40, title: String(repeating: "a long title ", count: 9))))
        for width: CGFloat in [283, 310] {
            let host = NSHostingView(rootView: line.frame(width: width).environment(\.dynamicTypeSize, .large))
            #expect(host.fittingSize == CGSize(width: width, height: Measures(.large).subheadline.line))
            let renderer = ImageRenderer(
                content: line.frame(width: width).background(Paint.canvas).environment(\.colorScheme, .dark))
            renderer.scale = CGFloat(Drawn.scale)
            let drawn = try Drawn(#require(renderer.cgImage))
            // "needs you" is the only thing in `text`, at the line's end.
            let end = CGRect(x: width - 20, y: 0, width: 20, height: Measures(.large).subheadline.line)
            #expect(drawn.has(.text, in: end))
            #expect(drawn.has(.accentFill, .dark))
        }
    }

    /// A bot without a card says so, in the place of its cards.
    @Test func aBotWithoutWorkSaysSo() async throws {
        let session = try await Demo().session
        let scene = Scene(name: "bot-empty", tab: .chats, place: .bot("lead"))
        for setting in Setting.all {
            let stage = try await stage(scene, session, setting)
            let labels = try await stage.heard().map(\.label)
            #expect(
                labels.prefix(3) == [
                    "lead", "Plans the work and writes the cards", "What lead works on stands here.",
                ])
            try stage.picture().keep("bot-empty-\(setting.name)")
        }
    }

    /// At every width with room for it, a mark stands on the line its state
    /// begins on, and "needs you" is on that line whole.
    @Test(arguments: [DynamicTypeSize.accessibility3, .accessibility5])
    func aMarkNeverPartsFromItsWord(size: DynamicTypeSize) throws {
        let line = Measures(size).subheadline.line
        // The room beside the lead of a row, on the narrowest phone.
        let narrowest = 375 - 2 * Space.margin - Space.lead - Space.m
        let states: [(Stands, Paint, Bool)] = [
            (.asksYou, .accentFill, true), (.notStarting, .badSoft, false),
        ]
        for (word, paint, isWhole) in states {
            let standing = Standing.of(.known(word))
            for bot in ["qa", "designer"] {
                for width in stride(from: narrowest, through: 640, by: 5) {
                    let words = SecondLineView(line: SecondLine(.words(bot), .status(standing)))
                        .frame(width: width, alignment: .leading)
                        .background(Paint.canvas)
                        .environment(\.dynamicTypeSize, size)
                        .environment(\.colorScheme, .dark)
                    let renderer = ImageRenderer(content: words)
                    renderer.scale = CGFloat(Drawn.scale)
                    let drawn = try Drawn(#require(renderer.cgImage))
                    // Only the state's word is `text` here.
                    let mark = try #require(drawn.rows(of: paint, .dark))
                    let word = try #require(drawn.rows(of: .text, .dark))
                    let middle = (mark.lowerBound + mark.upperBound) / 2
                    #expect(
                        word.lowerBound < middle && middle - word.lowerBound < line,
                        "\(standing.word) after \(bot), \(width) wide")
                    #expect(
                        !isWhole || word.upperBound - word.lowerBound < line,
                        "\(standing.word) after \(bot), \(width) wide")
                }
            }
        }
    }

    /// The middle of a mark is the middle of the small letters beside it. A
    /// mark was drawn about a point too low.
    @Test(arguments: [DynamicTypeSize.large, .xxxLarge, .accessibility3, .accessibility5])
    func aMarkStandsInTheMiddleOfTheSmallLetters(size: DynamicTypeSize) throws {
        for (mark, tone, paints) in [
            // In a tone that differs from its words, which the accent does not.
            (Standing.Mark.asks, Standing.Tone.good, (Paint.good, Paint.muted)),
            (.works, .good, (.good, .muted)), (.warns, .bad, (.bad, .text)),
            (.goes, .good, (.good, .muted)), (.stopped, .bad, (.bad, .text)),
            (.failed, .bad, (.badSoft, .text)),
        ] {
            let words = SecondLineView(line: SecondLine(.status(Standing(mark, "zzz", tone))))
                .fixedSize()
                .padding(Space.s)
                .background(Paint.canvas)
                .environment(\.dynamicTypeSize, size)
                .environment(\.colorScheme, .dark)
            let renderer = ImageRenderer(content: words)
            renderer.scale = CGFloat(Drawn.scale)
            let drawn = try Drawn(#require(renderer.cgImage))
            let middle = { (paint: Paint) in
                let rows = try #require(drawn.rows(of: paint, .dark))
                return (rows.lowerBound + rows.upperBound) / 2
            }
            let off = try middle(paints.0) - middle(paints.1)
            #expect(abs(off) <= 0.5, "\(mark) at \(size): \(off) too low")
        }
    }

    /// `more` are further fields of it.
    private static func card(
        _ number: Int, _ title: String, _ bot: String?, _ standing: String?, more: String = ""
    ) -> String {
        """
        {"number": \(number), "column": "in_progress", "title": "\(title)", "priority": "normal",
         "project": "shop", "assignee": \(bot.map { "{\"bot\": \"\($0)\"}" } ?? "null"),
         "updated_at_ms": 0, "standing": \(standing.map { "\"\($0)\"" } ?? "null")\(more)}
        """
    }
}
