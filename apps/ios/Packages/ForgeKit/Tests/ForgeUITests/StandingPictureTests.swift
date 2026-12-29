import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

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
        for setting in Setting.drawn {
            let stage = try await stage(.bots, session, setting)
            let heard = try await stage.heard()
            if setting.size == .large, setting.name != "375" {
                let said = heard.filter { $0.role == "AXButton" }.map(\.label)
                #expect(
                    said.prefix(9) == [
                        "Chat, Ask for a project, or anything else",
                        "lead, Plans the work and writes the cards",
                        "developer, card 83, Semicolons, not commas, working",
                        "mobile, card 86, Pair on the same network, queued",
                        "qa, The factory's chat, asks you",
                        "reviewer, card 80, Refund a part of an order, interrupted",
                        "designer, card 40, Apple Pay on the web, waits for Claude",
                        "writer, nightly-notes, working",
                        "support, card 84, Retry a failed payment, failed",
                    ])
                #expect(said.contains("retro-bot, Looks back after finished work"), "behind the prompt")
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
        let of = { (labels: [String]) in labels.filter { $0.hasPrefix("#7") } }
        for setting in Setting.drawn {
            let project = try await stage(.shop, session, setting)
            let onBoard = try await of(project.heard().map(\.label))
            try project.picture().keep("project-states-\(setting.name)")
            let bot = try await stage(
                Scene(name: "bot-states", tab: .bots, place: .bot("developer")), session, setting)
            let onBots = try await of(bot.heard().map(\.label))
            try bot.picture().keep("bot-states-\(setting.name)")
            guard setting.size == .large else { continue }
            #expect(
                onBoard == [
                    "#70 Export the orders, developer, can go on",
                    "#71 Tax rates, developer, comes in",
                    "#72 Faster search, developer, comes in after #71",
                    "#73 Print a receipt, developer, Claude Code doesn't start",
                    "#74 Gift cards, developer, didn't come in",
                    "#75 Opening hours, developer, can't start",
                    "#76 Two tills, developer, waits for #75", "#77 Dark mode, no bot yet",
                ], "\(setting.name)")
            // A time follows only what the last run's time belongs to.
            #expect(
                onBots == [
                    "#70 Export the orders, can go on, 5 min", "#71 Tax rates, comes in",
                    "#72 Faster search, comes in after #71",
                    "#73 Print a receipt, Claude Code doesn't start", "#74 Gift cards, didn't come in",
                    "#75 Opening hours, can't start", "#76 Two tills, waits for #75",
                ], "\(setting.name)")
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
