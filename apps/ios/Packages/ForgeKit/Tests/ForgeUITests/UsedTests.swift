import SwiftUI
import Testing

@testable import ForgeDemo
@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI
@testable import ForgeWire

/// Provider limits share one layout. The phone reports daily usage as a share
/// of a day's allowance and the Mac keeps its token counts.
@MainActor
@Suite(.serialized) struct Used {
    private static let unread = "Claude Code didn't answer in time"
    private static let days = [
        "Used in this factory", "Today, 21 percent of a day's share",
        "Wednesday, 60 percent of a day's share", "Tuesday, 65 percent of a day's share",
        "Monday, 45 percent of a day's share",
        "The bots needed you 3 times today. You answered in 4 min on average.",
        "1 thing went wrong today.",
    ]
    private static let about = "All your use of Claude counts, also outside Pixelbots."
    private static let weeks = [
        "Week, 49% used, resets Tuesday 10:00", "Week, Fable, 41% used, resets Tuesday 10:00",
    ]

    /// Run #152 waits for Claude.
    private static let held = """
        [{"id": "r", "number": 152, "bot": "mobile", "status": "waiting",
          "standing": "waits_for_claude", "channel": "#86", "card": 86, "created_at_ms": 1798109000000, "updated_at_ms": 1798109000000}]
        """

    /// 24 December, at so many minutes.
    private static func at(_ hour: Int, _ minute: Int) -> Int {
        1_798_070_400_000 + (hour * 60 + minute) * 60_000
    }

    private var atUsed: Whereabouts {
        let whereabouts = Whereabouts()
        whereabouts.push(.used)
        return whereabouts
    }

    /// The mockups' limits as `usage.limits` gives them, with another session
    /// or time. `read` is false before anything was read.
    private static func limits(
        percent: Int = 47, resets: Int = at(1, 0) + 24 * 3_600_000, readAt: Int = at(10, 41),
        unread: String? = nil, read: Bool = true
    ) -> String {
        let limits = """
            {"at_ms": \(readAt), "limits": [
              {"name": "session", "percent": \(percent), "resets_at_ms": \(resets)},
              {"name": "week", "percent": 49, "resets_at_ms": 1798538400000},
              {"name": "week, Fable", "percent": 41, "resets_at_ms": 1798538400000}]}
            """
        return """
            {"providers": [{"name": "Claude", "unread": \(unread.map { "\"\($0)\"" } ?? "null"),
                            "read": \(read ? limits : "null")}]}
            """
    }

    private func heard(
        _ name: String, _ link: StagedLink = StagedLink(), isAway: Bool = false
    ) async throws -> [String] {
        let session = try await Demo(link: link).session
        if isAway {
            await session.readLimits()
            link.lose(.macAway)
            try await until { session.reach != nil }
        }
        var said: [String] = []
        for var setting in [Setting.dark, .light] {
            // Include the last daily fact in the accessibility tree, below the fold.
            setting.screen.height = 1040
            let stage = try await Stage(
                PushedScreen(session: session, place: .used, tab: .chats), of: session, setting, atUsed)
            await session.settled()
            let heard = try await stage.heard()
            if setting.name == "dark" {
                said = heard.map(\.label)
                #expect(!heard.contains { $0.role == "AXButton" && $0.frame.minX == Space.margin })
            }
            try stage.picture().keep("used\(name)-\(setting.name)")
        }
        return said
    }

    @Test(arguments: [Setting.dark, .light, .ax5, Setting(name: "desk", screen: CGSize(width: 720, height: 940), foot: 0, head: 0)])
    func theLimitsSheetKeepsProvidersAndTheirWindowsApart(_ setting: Setting) async throws {
        let desk = setting.name == "desk"
        let limits = """
            {"providers":[
              {"name":"Claude","read":{"at_ms":\(Self.at(10, 42)),"limits":[
                {"name":"session","percent":7,"resets_at_ms":\(Self.at(13, 0))},
                {"name":"week","percent":100,"resets_at_ms":1798538400000},
                {"name":"week, Fable","percent":17,"resets_at_ms":1798538400000}]}},
              {"name":"Codex","read":{"at_ms":\(Self.at(10, 42)),"limits":[
                {"name":"week","percent":19,"resets_at_ms":1798538400000}]}}]}
            """
        let preview = #"{"mentioned":false,"channel":"all","runs":[],"note":":model codex gpt-6.1-sol","unknown_mentions":[]}"#
        let link = StagedLink(answers: [.usageLimits: limits, .channelPreview: preview], isWriting: false)
        let demo = try await Demo(link: link)
        demo.store.chat(.lead).draft = "Keep my message"
        let stage = try await Stage(
            UsedScreen(session: demo.session, store: demo.store, tab: .chats, isSheet: !desk)
                .environment(\.isDesk, desk),
            of: demo.session, setting)
        try await until { demo.session.limits.value?.limits.providers.count == 2 }
        await demo.session.settled()
        try await stage.settle()
        try stage.picture().keep(desk ? "desk-usage" : "phone-usage-\(setting.name)")
        let heard = try await stage.heard().map(\.label)
        #expect(!heard.contains { $0.contains("Message lead") })
        #expect(heard.first?.hasPrefix("Your Codex limits") == true, "\(heard.prefix(4))")
        #expect(heard.contains { $0.contains("Selected for this factory") })
        #expect(heard.contains { $0.contains("19% used") && $0.contains("Week") })
        if !setting.size.isAccessibilitySize {
            #expect(heard.contains { $0.contains("5-hour session") && $0.contains("7% used") })
            #expect(heard.contains { $0.contains("100% used") && $0.contains("Week") })
            #expect(heard.contains { $0.contains("17% used") && $0.contains("Fable") })
            #expect(heard.contains("Week, 100% used, reached, resets Tuesday 10:00"))
            #expect(heard.contains { $0.contains("tokens") } == desk)
        }
        #expect(try link.posts.isEmpty)
        #expect(demo.store.chat(.lead).draft == "Keep my message")
    }

    @Test func anUnavailableOrUnrecognizedSelectionMakesNoClaim() async throws {
        let link = StagedLink(isWriting: false)
        let demo = try await Demo(link: link)
        for note in [":model default", "unknown", ":model claude gpt"] {
            link.answer(.channelPreview, """
                {"mentioned":false,"channel":"all","runs":[],"note":"\(note)","unknown_mentions":[]}
                """)
            #expect(await demo.store.selectedProvider() == nil)
        }
        link.refuse(.channelPreview, "unknown method")
        #expect(await demo.store.selectedProvider() == nil)
        #expect(try link.posts.isEmpty)
    }

    @Test(arguments: [Setting.narrow, .ax5])
    func longWindowsKeepTheirValuesAndDoNotInventAReset(_ setting: Setting) async throws {
        let demo = try await Demo()
        let moment = demo.seen().moment
        let read = LimitsRead(atMs: moment.ms, limits: [
            UsageLimit(name: "week, additional model requests", percent: 0, resetsAtMs: nil),
            UsageLimit(name: "session", percent: 130, resetsAtMs: nil),
        ])
        let known = KnownLimits(UsageLimits(providers: [ProviderLimits(name: "Codex", read: read, unread: nil)]))
        let part = try #require(LimitsPart.all(known, problem: nil, runs: [], isAway: false, at: moment).first)
        let stage = try await Stage(
            LimitBars(part: part).padding(.horizontal, Space.margin),
            of: demo.session, setting)
        let rows = try await stage.heard()
        let zero = try #require(rows.first { $0.label == "Week, additional model requests, 0% used" })
        let full = try #require(rows.first { $0.label == "Session, 130% used, reached" })
        #expect(zero.frame.maxY < full.frame.minY)
        for row in [zero, full] {
            #expect(row.frame.minX >= Space.margin && row.frame.maxX <= setting.screen.width - Space.margin)
        }
        let picture = try stage.picture()
        #expect(picture.has(.failed, in: full.frame, setting.scheme))
        #expect(!picture.has(.accentFill, in: zero.frame, setting.scheme))
        try picture.keep("usage-long-\(setting.name)")
    }

    @Test func theLimitsStandOverTheDays() async throws {
        let said = try await heard("")
        let limits = ["Your Claude limits", "5-hour session, 47% used, resets tomorrow 01:00"] + Self.weeks
        let all = limits + [Self.about] + Self.days
        #expect(Array(said.prefix(12)) == all)
    }

    @Test func aLimitNearlyUsedAndOneReached() async throws {
        let near = StagedLink(answers: [.usageLimits: Self.limits(percent: 93, resets: Self.at(14, 5))])
        #expect(try await heard("-near", near)[at: 1] == "5-hour session, 93% used, nearly used, resets 14:05")
        let reached = Self.limits(percent: 100, resets: Self.at(14, 5))
        let said = try await heard(
            "-reached", StagedLink(answers: [.usageLimits: reached, .runList: Self.held]))
        #expect(said[at: 1] == "5-hour session, 100% used, reached, resets 14:05")
        #expect(said[at: 4] == "mobile goes on by itself once the limit resets.", "by its bot: a phone shows no run")
    }

    @Test func limitsThatCantBeRead() async throws {
        let unread = Self.limits(unread: Self.unread, read: false)
        let said = try await heard("-unread", StagedLink(answers: [.usageLimits: unread]))
        #expect(said.prefix(4) == ["Your Claude limits", "can't be read: \(Self.unread)", Self.about, Self.days[0]])
        #expect(!said.contains("Try again"))
        let old = Self.limits(readAt: Self.at(10, 2), unread: Self.unread)
        let before = try await heard("-old", StagedLink(answers: [.usageLimits: old]))
        #expect(before[at: 0] == "Your Claude limits · as of 10:02")
        #expect(before[at: 4] == "can't be read now: \(Self.unread)")
    }

    @Test func withoutTheMacItsHowThingsStood() async throws {
        let old = StagedLink(answers: [.usageLimits: Self.limits(resets: Self.at(10, 43))])
        let said = try await heard("-reset-passed", old, isAway: true)
        let limits = ["Your Claude limits · as of 10:41", "5-hour session, its reset has passed"] + Self.weeks
        #expect(Array(said.dropFirst(1).prefix(4)) == limits)
    }

    /// Until the first is there, nothing stands for the second.
    @Test func aFirstReadIsWaitedFor() async throws {
        let link = StagedLink(held: [.usageSummary, .usageLimits])
        let session = Session(link: link, clock: .demo(), grace: .zero)
        session.start()
        try await until { session.shown != nil }
        for setting in [Setting.dark, .light] {
            let stage = try await Stage(
                PushedScreen(session: session, place: .used, tab: .chats), of: session, setting, atUsed)
            let said = try await stage.heard().map(\.label)
            #expect(said.first == "Your Claude limits" && !said.contains(Self.days[0]))
            let drawn = try stage.picture()
            try drawn.keep("used-loading-\(setting.name)")
            #expect(drawn.has(.raised, setting.scheme))
        }
    }

    /// While the Mac is at its first read it's asked again by itself.
    @Test func theMacIsAskedAgainWhileItReads() async throws {
        let link = StagedLink(answers: [.usageLimits: Self.limits(read: false)])
        let session = try await Demo(link: link).session
        let stage = try await Stage(
            PushedScreen(session: session, place: .used, tab: .chats), of: session, .dark, atUsed)
        #expect(try await stage.heard().map(\.label).prefix(2) == ["Your Claude limits", Self.days[0]])
        link.answer(.usageLimits, Self.limits())
        try await Task.sleep(for: .seconds(2.5))
        #expect(try await stage.heard()[at: 1]?.label == "5-hour session, 47% used, resets tomorrow 01:00")
        link.answer(.usageLimits, Self.limits(percent: 48))
        try await Task.sleep(for: .seconds(2.5))
        #expect(try await stage.heard()[at: 1]?.label.contains("47") == true, "and then not so soon")
    }

    @Test func aFailureStandsWhereTheThingWouldBe() async throws {
        let link = StagedLink()
        link.refuse(.usageSummary, "the disk is full")
        let session = try await Demo(link: link).session
        let one = try await Stage(
            PushedScreen(session: session, place: .used, tab: .chats), of: session, .dark, atUsed)
        await session.settled()
        let said = try await one.heard().map(\.label)
        #expect(said[at: 5] == Self.days[0])
        #expect(Set(said.dropFirst(6).prefix(2)) == ["the disk is full", "Try again"])
        try one.picture().keep("used-days-unread-dark")

        // Both the same way: said once, over both.
        let words = "the disk is full"
        let other = StagedLink()
        other.refuse(.usageSummary, words)
        other.refuse(.usageLimits, words)
        let both = try await Demo(link: other).session
        let stage = try await Stage(
            PushedScreen(session: both, place: .used, tab: .chats), of: both, .dark, atUsed)
        await both.settled()
        let once = try await stage.heard().map(\.label)
        #expect(Set(once.prefix(2)) == [words, "Try again"])
        #expect(once.count { $0 == words } == 1 && !once.contains(Self.days[0]))
    }
}

extension Array {
    /// Nothing where there's none: a list that's shorter than expected fails
    /// its test and doesn't end the run.
    subscript(at index: Int) -> Element? { indices.contains(index) ? self[index] : nil }
}
