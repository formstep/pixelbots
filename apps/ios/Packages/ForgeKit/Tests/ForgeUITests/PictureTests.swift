import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI

/// The tabs drawn on a Mac at a phone's size. They aren't compared with a
/// kept picture: a Mac sets type otherwise than a phone, and the system's
/// bar isn't in them (docs/spec-ios.md §12.1). What's checked is that a
/// screen has its colors and its measures; `FORGE_SHOTS=<folder>` keeps the
/// pictures for looking.
@MainActor
@Suite(.serialized) struct Pictures {
    @Test(arguments: Tabs.allCases)
    func eachTabIsDrawnInItsColors(tab: Tabs) async throws {
        let session = try await Demo().session
        let paints: [Paint] =
            switch tab {
            case .bots: [.good, .botSky, .botLime, .botViolet, .botOrchid, .botTeal, .botRose]
            case .board: [.botSky, .botLime, .botViolet]
            case .factory: [.bad, .good, .botLime, .botViolet, .botRose]
            }
        for setting in Setting.all {
            let drawn = try await draw(tab, session, setting, tab.rawValue.lowercased())
            // The largest text leaves room for the first rows only.
            let all = setting.size == .large ? paints : []
            let missing = ([.canvas, .text, .muted, .accentFill, .field, .raised] + all)
                .filter { !drawn.has($0, setting.scheme) }
            #expect(missing == [], "\(tab), \(setting.name)")
            expectOneLine(drawn, setting, tab)
        }
    }

    @Test func theEndOfEachTabClearsTheDock() async throws {
        let session = try await Demo().session
        for tab in Tabs.allCases {
            for setting in Setting.all {
                let stage = try await stage(tab, session, setting)
                try await stage.scroll()
                let drawn = try stage.picture()
                try drawn.keep("\(tab.rawValue.lowercased())-end-\(setting.name)")
                // The dock begins 146 from the foot with one line of text.
                let dock = setting.screen.height - setting.foot - Space.tap - Space.m
                    - setting.prompt
                let over = CGRect(
                    x: 0, y: dock - Space.xxl, width: setting.screen.width, height: Space.xxl)
                #expect(drawn.isOnly(.canvas, in: over, setting.scheme), "\(tab) \(setting.name)")
            }
        }
    }

    @Test func aFirstLoadHasItsNameAndTheDockAtOnceAndThenThreeRows() async throws {
        let held: Set<StagedLink.Method> = [.botList, .approvalList, .boardShow, .runList]
        let session = Session(link: StagedLink(held: held), clock: .demo(), grace: .zero)
        session.start()
        try await until { session.shown != nil }
        for tab in Tabs.allCases {
            for setting in Setting.all {
                let stage = try await Stage(
                    FirstScreen(session: session, tab: tab), of: session, setting, at(tab))
                let list = CGRect(x: 0, y: 180, width: setting.screen.width, height: 400)
                if setting.size == .large {
                    #expect(try stage.picture().isOnly(.canvas, in: list, setting.scheme))
                }
                try await stage.settle(for: .milliseconds(500))
                let drawn = try stage.picture()
                #expect(!drawn.isOnly(.canvas, in: list, setting.scheme))
                #expect(drawn.has(.text, setting.scheme))
                expectOneLine(drawn, setting, tab)
                try drawn.keep("\(tab.rawValue.lowercased())-loading-\(setting.name)")
            }
        }
    }

    @Test func anEmptyTabSaysWhatWouldBeThere() async throws {
        let link = StagedLink(answers: [
            .botList: "[]", .channelList: "[]", .runList: "[]", .approvalList: "[]",
            .boardShow: """
            {"project": "shop", "columns": [{"column": "backlog", "starts": []}], "cards": []}
            """,
            .routineList: """
            {"host": null, "here": true, "this_mac": "m", "paused_at_ms": null, "routines": []}
            """,
        ])
        let session = try await Demo(link: link).session
        for (tab, said) in [
            (Tabs.bots, "This factory has no bots yet."), (.board, "No cards yet."),
            (.factory, "Nothing is going on."),
        ] {
            for setting in Setting.all {
                let stage = try await stage(tab, session, setting)
                let heard = try await stage.heard()
                #expect(heard.contains { $0.label.hasPrefix(said) }, "\(tab)")
                let drawn = try stage.picture()
                #expect(!drawn.has(.field, setting.scheme), "nobody would get what's written")
                #expect(!drawn.has(.accentFill, setting.scheme), "nothing waits")
                try drawn.keep("\(tab.rawValue.lowercased())-empty-\(setting.name)")
            }
        }
    }

    @Test func anEmptyBoardAndFactoryWithBotsKeepThePrompt() async throws {
        let link = StagedLink(answers: [
            .runList: "[]", .approvalList: "[]",
            .boardShow: """
            {"project": "shop", "columns": [{"column": "backlog", "starts": []}], "cards": []}
            """,
            .routineList: """
            {"host": null, "here": true, "this_mac": "m", "paused_at_ms": null, "routines": []}
            """,
        ])
        let session = try await Demo(link: link).session
        for (tab, said) in [(Tabs.board, "No cards yet."), (.factory, "Nothing is going on.")] {
            for setting in Setting.all {
                let stage = try await stage(tab, session, setting)
                let heard = try await stage.heard()
                #expect(heard.contains { $0.label.hasPrefix(said) }, "\(tab)")
                let drawn = try stage.picture()
                expectOneLine(drawn, setting, tab)
                try drawn.keep("\(tab.rawValue.lowercased())-empty-bots-\(setting.name)")
            }
        }
    }

    @Test func aFailedReadStandsOverWhatWasThere() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        let words = "the factory acme is being loaded again; try in a moment"
        for method in [StagedLink.Method.botList, .boardShow, .runList] {
            link.refuse(method, words)
        }
        demo.store.retry([.bots, .board(project: "shop"), .runs])
        await demo.session.settled()
        for tab in Tabs.allCases {
            for setting in Setting.all {
                let stage = try await stage(tab, demo.session, setting)
                let heard = try await stage.heard()
                let said = try #require(heard.first { $0.label == words }, "\(tab)")
                let again = try #require(heard.first { $0.label == "Try again" }, "\(tab)")
                if setting.size.isAccessibilitySize {
                    #expect(again.frame.minY - said.frame.maxY == Space.m, "\(tab)")
                    #expect(again.frame.height >= Space.tap)
                }
                let drawn = try stage.picture()
                expectOneLine(drawn, setting, tab)
                #expect(drawn.has(.bad, setting.scheme) && drawn.has(.botLime, setting.scheme)
                    || setting.size != .large)
                try drawn.keep("\(tab.rawValue.lowercased())-failed-\(setting.name)")
            }
        }
    }

    @Test(arguments: [Why.macAway, .relayAway, .offline, .tooMany])
    func theReachLineStandsOverEverything(why: Why) async throws {
        let link = StagedLink()
        let session = try await Demo(link: link).session
        link.lose(why)
        try await until { session.reach != nil }
        for tab in why == .macAway ? Tabs.allCases : [.bots] {
            for setting in Setting.all {
                let stage = try await stage(tab, session, setting)
                let head = try #require(session.reach).head
                let heard = try await stage.heard()
                #expect(heard.first?.label.hasPrefix(head) == true, "\(tab)")
                let drawn = try stage.picture()
                expectOneLine(drawn, setting, tab)
                try drawn.keep("\(tab.rawValue.lowercased())-\(why)-\(setting.name)")
            }
        }
    }

    @Test func aLongBoardEndsWithShowAll() async throws {
        let card = { (number: Int, column: String, title: String, bot: String, more: String) in
            """
            {"number": \(number), "project": "shop", "column": "\(column)", "place": null,
             "title": "\(title)", "priority": "normal", "assignee": {"bot": "\(bot)"},
             "updated_at_ms": \(number), "waits_for": [], "run": null\(more)}
            """
        }
        let done = (34...70).map { number in
            let isLong = number == 70
            let title =
                isLong
                ? "Refunds over the limit need a second approval from someone in finance before they go out"
                : "Export button"
            return card(number, "done", title, isLong ? "developer" : "designer", "")
        }
        let columns = ["in_progress", "review", "done"].map {
            "{\"column\": \"\($0)\", \"starts\": []}"
        }
        let going = [card(72, "in_progress", "Invoice PDF", "designer", "")]
        let link = StagedLink(answers: [
            .boardShow: """
            {"project": "shop", "columns": [\(columns.joined(separator: ","))],
             "cards": [\((going + done).joined(separator: ","))]}
            """
        ])
        let session = try await Demo(link: link).session
        for setting in Setting.all {
            let stage = try await stage(.board, session, setting)
            try await stage.scroll()
            let heard = try await stage.heard()
            #expect(heard.contains { $0.label == "Show all 37" })
            try stage.picture().keep("board-long-\(setting.name)")
        }
    }

    @Test func severalBoardsShowTheirMenusButton() async throws {
        let session = try await Demo(link: StagedLink.twoBoards).session
        for setting in Setting.all {
            let stage = try await stage(.board, session, setting)
            let heard = try await stage.heard()
            #expect(heard.contains { $0.role == "AXMenuButton" }, "\(setting.name)")
            try stage.picture().keep("boards-\(setting.name)")
        }
    }

    /// Between the bar's buttons, over the prompt's edge, and beside and
    /// under the dock.
    @Test func nothingShowsThroughAtTheEdges() async throws {
        let session = try await Demo().session
        for isSolid in [false, true] {
            for by in stride(from: CGFloat(20), to: 100, by: 11) {
                let stage = try await stage(.factory, session, .dark.with { $0.isSolid = isSolid })
                try await stage.scroll(by: by)
                let drawn = try stage.picture()
                if by == 53 { try drawn.keep("factory-scrolled\(isSolid ? "-solid" : "")") }
                for area in [
                    CGRect(x: 130, y: 0, width: 180, height: Stage.bar),
                    CGRect(x: 0, y: Stage.bar - 8, width: 402, height: 8),
                    CGRect(x: 0, y: 720, width: 402, height: 7),
                    CGRect(x: 0, y: 720, width: 15, height: 154),
                    CGRect(x: 0, y: 785, width: 402, height: 10),
                    CGRect(x: 0, y: 841, width: 402, height: 33),
                ] {
                    #expect(drawn.isOnly(.canvas, in: area), "\(area), scrolled \(by)")
                }
            }
        }
    }

    @Test func thePromptAndTheTabsMeasureWhatIsDrawn() async throws {
        let session = try await Demo().session
        let drawn = try await stage(.board, session, .dark).picture()
        // 34 of safe foot, tabs of 44, 12, and a prompt of 56.
        #expect(drawn.isOnly(.field, in: CGRect(x: 65, y: 730, width: 8, height: 52)))
        #expect(drawn.isOnly(.raised, in: CGRect(x: 26.5, y: 755, width: 5, height: 2)))
        #expect(drawn.isOnly(.field, in: CGRect(x: 18, y: 755, width: 7, height: 2)))
        // Board's capsule: 64 wide in the middle, 16 from its neighbors.
        #expect(drawn.isOnly(.raised, in: CGRect(x: 170, y: 817, width: 12, height: 2)))
        #expect(drawn.isOnly(.raised, in: CGRect(x: 195, y: 797, width: 12, height: 3)))
        #expect(drawn.isOnly(.canvas, in: CGRect(x: 154, y: 797, width: 14, height: 42)))
        // Without a home indicator the tabs stand 8 over the edge.
        let without = try await stage(.board, session, .dark.with { $0.foot = 0 }).picture()
        #expect(without.isOnly(.raised, in: CGRect(x: 195, y: 823, width: 12, height: 3)))
        #expect(without.isOnly(.canvas, in: CGRect(x: 0, y: 867, width: 402, height: 7)))
    }

    @Test func writingTakesTheTabsAwayAndThePromptGrowsToSixLines() async throws {
        let session = try await Demo().session
        let texts = [
            ("writing", "@developer the CSV export needs a header row, so that"),
            ("writing-long", String(repeating: "one line of words and more\n", count: 12)),
        ]
        for (name, text) in texts {
            for setting in Setting.all.map({ $0.with { $0.foot = Setting.keyboard } }) {
                let whereabouts = at(.bots)
                whereabouts.draft = text
                let stage = try await Stage(
                    FirstScreen(session: session, tab: .bots), of: session, setting, whereabouts)
                try await stage.write()
                let heard = try await stage.heard()
                #expect(!heard.contains { $0.role == "AXTabGroup" }, "\(setting.name)")
                let drawn = try stage.picture()
                try drawn.keep("bots-\(name)-\(setting.name)")
                let foot = setting.screen.height - Setting.keyboard
                let under = CGRect(x: 0, y: foot - 7, width: setting.screen.width, height: 6)
                #expect(drawn.isOnly(.canvas, in: under, setting.scheme), "8 over the keyboard")
                // Its top stays 8 under the bar, however much is written.
                let over = CGRect(x: 130, y: Stage.bar, width: 100, height: 7)
                #expect(drawn.isOnly(.canvas, in: over, setting.scheme) || name == "writing")
                // At the largest text that leaves less than a line of the
                // list, which would only be scraps.
                if name == "writing-long", setting.size != .large {
                    let free = CGRect(
                        x: 0, y: Stage.bar, width: setting.screen.width, height: 33)
                    #expect(drawn.isOnly(.canvas, in: free, setting.scheme))
                }
            }
        }
    }

    /// A line of the list that would only show in the two fades is no line:
    /// between the bar and a full prompt it's canvas then.
    @Test func aFullPromptLeavesNoScrapsOfTheList() async throws {
        let link = StagedLink()
        let session = try await Demo(link: link).session
        let wide = Setting.dark.with { $0.foot = Setting.keyboard }
        for isAway in [false, true] {
            if isAway {
                link.lose(.macAway)
                try await until { session.reach != nil }
            }
            // The reach line, pinned at this size, takes its part of the room.
            let setting = wide.with {
                $0.name = isAway ? "xxxl-away" : "ax3-402"
                $0.size = isAway ? .xxxLarge : .accessibility3
                if isAway { $0.screen = CGSize(width: 393, height: 852) }
            }
            let whereabouts = at(.bots)
            whereabouts.draft = String(repeating: "one line of words\n", count: 12)
            let stage = try await Stage(
                FirstScreen(session: session, tab: .bots), of: session, setting, whereabouts)
            try await stage.write()
            let drawn = try stage.picture()
            try drawn.keep("bots-full-\(setting.name)")
            let line = Measures(setting.size).line
            let prompt = 6 * line + 2 * Fixed.promptWords + Fixed.prompt - Space.tap
                + (setting.size.isAccessibilitySize ? Space.tap : 0)
            let dock = setting.screen.height - Setting.keyboard - Space.s - prompt
            var top = Stage.bar
            if isAway {
                let head = try #require(session.reach).head
                let said = try await stage.heard().first { $0.label.hasPrefix(head) }
                top = try #require(said).frame.maxY
            }
            #expect(dock - top > line, "\(setting.name): the old rule would show the list")
            #expect(dock - top < line + Space.l + Space.xxl, "\(setting.name)")
            let free = CGRect(x: 0, y: top, width: setting.screen.width, height: dock - top - 1)
            #expect(drawn.isOnly(.canvas, in: free, setting.scheme), "\(setting.name)")
        }
    }

    /// At the accessibility sizes a draft you aren't writing takes two lines
    /// at most, so the list stays. At the others it keeps its height.
    @Test func aDraftAtRestLeavesTheListInReach() async throws {
        let session = try await Demo().session
        let narrow = Setting.largest.with {
            $0.name = "375-ax5"
            $0.size = .accessibility5
            $0.screen = CGSize(width: 375, height: 667)
            $0.foot = 0
        }
        let long = (1...8).map { "row \($0)" }.joined(separator: "\n") + " End"
        // From its first row to its last, as the words stand at its side.
        let height = { (drawn: Drawn, setting: Setting) in
            let rows = try #require(drawn.rows(of: .field, setting.scheme))
            return rows.upperBound - rows.lowerBound + 1 / CGFloat(Drawn.scale) + 2 * Space.hair
        }
        for (draft, atRest, grown) in [("row", 1, 1), ("row\nrow", 2, 2), (long, 2, 6)] {
            for setting in [Setting.dark, .largest, narrow] {
                let isLarge = setting.size.isAccessibilitySize
                let line = Measures(setting.size).line
                let whereabouts = at(.bots)
                whereabouts.draft = draft
                let stage = try await Stage(
                    FirstScreen(session: session, tab: .bots), of: session, setting, whereabouts)
                let drawn = try stage.picture()
                try drawn.keep("bots-rest-\(grown)-\(setting.name)")
                let lines = CGFloat(isLarge ? atRest : grown)
                let high = setting.prompt + (lines - 1) * line + (isLarge ? Space.tap : 0)
                let measured = try height(drawn, setting)
                // A Mac's line of Body is up to 2 lower than a phone's.
                #expect(abs(measured - high) <= 2 * lines, "\(setting.name), \(grown): \(measured), \(high)")
                let list = CGRect(x: 0, y: Stage.bar, width: setting.screen.width, height: 100)
                #expect(!drawn.isOnly(.canvas, in: list, setting.scheme), "the list shows")
                if isLarge, atRest == 2 {
                    let top = try #require(drawn.rows(of: .field, setting.scheme)).lowerBound
                    let second = CGRect(
                        x: 2 * Space.l, y: top + Fixed.promptWords + line + Space.s,
                        width: setting.screen.width / 2, height: line - Space.s)
                    #expect(!drawn.isOnly(.field, in: second, setting.scheme), "the second line")
                }
                let heard = try await stage.heard()
                #expect(heard.contains { $0.value == draft }, "VoiceOver reads all of it")
                #expect(!heard.contains { $0.label == draft }, "and once")

                try await stage.write()
                #expect(whereabouts.draft == draft)
                if grown == 6, isLarge {
                    let written = try height(stage.picture(), setting)
                    #expect(written > measured + line, "\(setting.name)")
                }
            }
        }
    }

    /// The field under them can be a little lower than the words' own lines,
    /// and that mustn't cost them the second.
    @Test(arguments: DynamicTypeSize.allCases.filter(\.isAccessibilitySize))
    func theWordsAtRestKeepTheirSecondLine(size: DynamicTypeSize) throws {
        let line = Measures(size).line
        let draw = { (draft: String, limit: Int, short: CGFloat) in
            let words = Resting(draft: draft, lines: limit)
                .frame(width: 300, height: 2 * line - short)
                .frame(height: 4 * line, alignment: .top)
                .background(Paint.field)
                .environment(\.dynamicTypeSize, size)
                .environment(\.colorScheme, .dark)
            let renderer = ImageRenderer(content: words)
            renderer.scale = CGFloat(Drawn.scale)
            return try Drawn(#require(renderer.cgImage))
        }
        let two = "row\nrow"
        let more = two + "\nrow"
        for draft in [two, more] {
            // With room to spare.
            let whole = try draw(draft, 2, -line)
            let rows = try #require(whole.rows(of: .text, .dark))
            #expect(rows.upperBound - rows.lowerBound > line, "both lines")
            for short: CGFloat in [0, 0.5, 2, 4] {
                let drawn = try draw(draft, 2, short)
                #expect(drawn.looksLike(whole), "\(draft.debugDescription), \(short) short")
            }
        }
        let uncut = try draw(two, 6, -line)
        #expect(try draw(two, 2, 0).looksLike(uncut), "no … when nothing follows")
        #expect(try !draw(more, 2, 0).looksLike(uncut), "… when more follows")
    }

    /// At every width with room for it, a mark stands on the line its state
    /// begins on, and "asks you" is on that line whole.
    @Test(arguments: [DynamicTypeSize.accessibility3, .accessibility5])
    func aMarkNeverPartsFromItsWord(size: DynamicTypeSize) throws {
        let line = Measures(size).subheadline.line
        // The room beside the lead of a row, on the narrowest phone.
        let narrowest = 375 - 2 * Space.margin - Measures(size).lead - Space.m
        let states: [(WaitReason, Paint, Bool)] = [
            (.permission, .accentFill, true), (.start, .bad, false),
        ]
        for (reason, paint, isWhole) in states {
            let standing = Standing.of(run: .known(.waiting), waits: .known(reason))
            for bot in ["ops", "designer"] {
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

    // MARK: Drawing

    /// An empty prompt has the height of one line, whatever was drawn before.
    private func expectOneLine(_ drawn: Drawn, _ setting: Setting, _ tab: Tabs) {
        let high = drawn.promptHeight(setting.scheme)
        #expect(high == setting.prompt, "\(tab), \(setting.name)")
    }

    private func at(_ tab: Tabs) -> Whereabouts {
        let whereabouts = Whereabouts()
        if tab != whereabouts.tab { whereabouts.tap(tab) }
        return whereabouts
    }

    private func stage(_ tab: Tabs, _ session: Session, _ setting: Setting) async throws -> Stage {
        try await Stage(FirstScreen(session: session, tab: tab), of: session, setting, at(tab))
    }

    private func draw(
        _ tab: Tabs, _ session: Session, _ setting: Setting, _ name: String
    ) async throws -> Drawn {
        let drawn = try await stage(tab, session, setting).picture()
        try drawn.keep("\(name)-\(setting.name)")
        return drawn
    }
}
