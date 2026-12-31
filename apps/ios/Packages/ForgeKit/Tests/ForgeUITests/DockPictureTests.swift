import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI
@testable import ForgeWire

/// What stands at a screen's foot: the prompt and the tabs.
extension Pictures {
    /// Where the hint doesn't fit on a line, the prompt grows by one.
    @Test func aHintIsNeverCut() async throws {
        let session = try await Demo(factory: "notes-app").session
        let tightest = Setting.narrow.with {
            $0.name = "375-ax5"
            $0.size = .accessibility5
        }
        for (setting, lines) in [
            (Setting.dark, 1), (.narrow, 1), (.largest, 2), (.ax5, 2), (tightest, 2),
        ] as [(Setting, CGFloat)] {
            let drawn = try await stage(.chats, session, setting).picture()
            let high = drawn.promptHeight(setting.scheme)
            // A Mac's line of Body is up to 2 lower than a phone's.
            let line = Measures(setting.size).line
            #expect(abs(high - setting.prompt - (lines - 1) * line) <= 2 * lines, "\(setting.name)")
            try drawn.keep("chats-no-lead-hint-\(setting.name)")
        }
    }

    /// The count is amber on its tab, and grows sideways with its number.
    @Test func howManyWaitStandsOnTheTab() async throws {
        let session = try await Demo().session
        let at = CGRect(x: 95 + Fixed.tabCount.width, y: 796 + Fixed.tabCount.height, width: 18, height: 18)
        for scene in [Scene.waiting, .chats] {
            let drawn = try await stage(scene, session, .dark).picture()
            #expect(drawn.has(.accentFill, in: at) && drawn.has(.onAccent, in: at), "\(scene)")
        }
        let none = try await Demo(link: StagedLink(answers: [.approvalList: "[]"])).session
        #expect(try await !stage(.chats, none, .dark).picture().has(.accentFill, in: at))
    }

    @Test func thePromptAndTheTabsMeasureWhatIsDrawn() async throws {
        let session = try await Demo().session
        let drawn = try await stage(.chats, session, .dark).picture()
        // 34 of safe foot, tabs of 44, 12, and a prompt of 100.
        let rows = try #require(drawn.promptRows(.dark))
        #expect(rows.count == 100 * Drawn.scale && rows.lowerBound == 684 * Drawn.scale)
        // The words are over the buttons, and the row's leading end is free.
        #expect(drawn.has(.muted, in: CGRect(x: 30, y: 701, width: 200, height: 22)))
        #expect(drawn.isOnly(.field, in: CGRect(x: 40, y: 734, width: 250, height: 47)))
        // The button to talk beside the one that sends: discs of 36, 8 apart.
        #expect(drawn.isOnly(.raised, in: CGRect(x: 298.5, y: 755, width: 5, height: 2)))
        #expect(drawn.isOnly(.field, in: CGRect(x: 333, y: 755, width: 6, height: 2)))
        #expect(drawn.isOnly(.raised, in: CGRect(x: 342.5, y: 755, width: 5, height: 2)))
        #expect(drawn.isOnly(.field, in: CGRect(x: 377.5, y: 755, width: 7, height: 2)))
        #expect(drawn.isOnly(.canvas, in: CGRect(x: 0, y: 785, width: 402, height: 10)))
        // The capsule of Chats: 64 by 44, 10 from the next one's.
        #expect(drawn.isOnly(.raised, in: CGRect(x: 23, y: 817, width: 8, height: 2)))
        for y in [797.0, 836] {
            #expect(drawn.isOnly(.raised, in: CGRect(x: 47, y: y, width: 12, height: 3)))
        }
        #expect(drawn.isOnly(.canvas, in: CGRect(x: 86, y: 797, width: 8, height: 42)))
        // Of a tab that isn't chosen there's the symbol, and no word under it.
        let results = CGRect(x: 169, y: 796, width: 64, height: 44)
        let symbol = results.insetBy(dx: 19, dy: 9)
        #expect(drawn.has(.muted, in: symbol))
        let (over, rest) = results.divided(atDistance: 8, from: .minYEdge)
        let under = rest.divided(atDistance: 8, from: .maxYEdge).slice
        #expect(drawn.isOnly(.canvas, in: over) && drawn.isOnly(.canvas, in: under))
        // Without a home indicator the tabs stand 8 over the edge.
        let without = try await stage(.chats, session, .dark.with { $0.foot = 0 }).picture()
        #expect(without.isOnly(.raised, in: CGRect(x: 47, y: 823, width: 12, height: 3)))
        #expect(without.isOnly(.canvas, in: CGRect(x: 0, y: 867, width: 402, height: 7)))
    }

    /// Where there's nobody to write to, the tabs stand as near the edge.
    @Test func theTabsStandInOnePlaceOnEveryTab() async throws {
        let session = try await Demo().session
        for tab in Tabs.allCases {
            let scene = Scene(name: "\(tab)", tab: tab)
            let bar = try await stage(scene, session, .dark).heard().first { $0.role == "AXTabGroup" }
            // From the first one's capsule to the last one's.
            #expect(bar?.frame == CGRect(x: 21, y: 796, width: 360, height: 44), "\(tab)")
        }
    }

    @Test func writingTakesTheTabsAwayAndThePromptGrowsToSixLines() async throws {
        // Without the line over the prompt, which has its own test.
        let link = StagedLink()
        link.refuse(.channelPreview, "not now")
        let session = try await Demo(link: link).session
        let texts = [
            ("writing", "@developer the CSV export needs a header row, so that"),
            ("writing-long", String(repeating: "one line of words and more\n", count: 12)),
        ]
        for (name, text) in texts {
            for setting in Setting.all.map({ $0.with { $0.foot = Setting.keyboard } }) {
                let whereabouts = at(.chats)
                whereabouts.draft = text
                let stage = try await Stage(
                    FirstScreen(session: session, tab: .chats), of: session, setting, whereabouts)
                try await stage.write()
                let heard = try await stage.heard()
                #expect(!heard.contains { $0.role == "AXTabGroup" }, "\(setting.name)")
                let drawn = try stage.picture()
                try drawn.keep("chats-\(name)-\(setting.name)")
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
                        x: 0, y: Stage.bar, width: setting.screen.width, height: Self.leftFree)
                    #expect(drawn.isOnly(.canvas, in: free, setting.scheme))
                }
            }
        }
    }

    /// What failed here now and then: another test held the main thread, and
    /// the prompt was still on its way when the picture was taken.
    @Test func aPictureWaitsForThePromptHoweverLateItMoves() async throws {
        // Without the line over the prompt, which has its own test.
        let link = StagedLink()
        link.refuse(.channelPreview, "not now")
        let session = try await Demo(link: link).session
        let setting = Setting.largest.with { $0.foot = Setting.keyboard }
        let whereabouts = at(.chats)
        whereabouts.draft = String(repeating: "one line of words and more\n", count: 12)
        let stage = try await Stage(
            FirstScreen(session: session, tab: .chats), of: session, setting, whereabouts)
        Task { @MainActor in
            let end = ContinuousClock.now + .milliseconds(900)
            while ContinuousClock.now < end {}
        }
        try await stage.write()
        let free = CGRect(x: 0, y: Stage.bar, width: setting.screen.width, height: Self.leftFree)
        #expect(try stage.picture().isOnly(.canvas, in: free))
    }

    /// A line of the list that would only show in the two fades is no line:
    /// between the bar and a full prompt it's canvas then.
    @Test func aFullPromptLeavesNoScrapsOfTheList() async throws {
        let link = StagedLink()
        link.refuse(.channelPreview, "not now")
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
                if isAway { $0.screen = CGSize(width: 420, height: 912) }
            }
            let whereabouts = at(.chats)
            whereabouts.draft = String(repeating: "one line of words\n", count: 12)
            let stage = try await Stage(
                FirstScreen(session: session, tab: .chats), of: session, setting, whereabouts)
            try await stage.write()
            let drawn = try stage.picture()
            try drawn.keep("chats-full-\(setting.name)")
            let line = Measures(setting.size).line
            let prompt = setting.prompt + 5 * line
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
    @Test(arguments: [Tabs.chats])
    func aDraftAtRestLeavesTheListInReach(tab: Tabs) async throws {
        // Without the line over the prompt, which has its own test.
        let link = StagedLink()
        link.refuse(.channelPreview, "not now")
        let session = try await Demo(link: link).session
        let narrow = Setting.largest.with {
            $0.name = "375-ax5"
            $0.size = .accessibility5
            $0.screen = CGSize(width: 375, height: 667)
            $0.foot = 0
        }
        let long = (1...8).map { "row \($0)" }.joined(separator: "\n") + " End"
        // From its first row to its last, as the words stand at its side.
        let height = { (drawn: Drawn, setting: Setting) in
            drawn.promptHeight(setting.scheme)
        }
        for (draft, atRest, grown) in [("row", 1, 1), ("row\nrow", 2, 2), (long, 2, 6)] {
            for setting in [Setting.dark, .largest, narrow] {
                let isLarge = setting.size.isAccessibilitySize
                let line = Measures(setting.size).line
                let whereabouts = at(tab)
                whereabouts.draft = draft
                let stage = try await Stage(
                    FirstScreen(session: session, tab: tab), of: session, setting, whereabouts)
                let drawn = try stage.picture()
                try drawn.keep("\(tab)-rest-\(grown)-\(setting.name)")
                let lines = CGFloat(isLarge ? atRest : grown)
                let high = setting.prompt + (lines - 1) * line
                let measured = height(drawn, setting)
                // A Mac's line of Body is up to 2 lower than a phone's.
                #expect(abs(measured - high) <= 2 * lines, "\(setting.name), \(grown): \(measured), \(high)")
                let list = CGRect(x: 0, y: Stage.bar, width: setting.screen.width, height: 100)
                #expect(!drawn.isOnly(.canvas, in: list, setting.scheme), "the list shows")
                if isLarge, atRest == 2 {
                    let rows = try #require(drawn.promptRows(setting.scheme))
                    let top = CGFloat(rows.lowerBound) / CGFloat(Drawn.scale)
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
                    let picture = try stage.picture()
                    try picture.keep("\(tab)-written-\(setting.name)")
                    let written = try height(picture, setting)
                    #expect(written > measured + line, "\(setting.name)")
                }
            }
        }
    }

    /// The field under them can be a little lower than the words' own lines,
    /// and that mustn't cost them the second.
    @Test(arguments: DynamicTypeSize.allCases.filter { $0.isAccessibilitySize })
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

    /// What a prompt of six lines leaves under the bar at the largest text
    /// drawn here, less what its own edge takes: a line of the app's face is
    /// a point higher on a Mac than one of the system's was.
    private static let leftFree: CGFloat = 28
}
