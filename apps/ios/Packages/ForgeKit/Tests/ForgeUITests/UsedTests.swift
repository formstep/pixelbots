import SwiftUI
import Testing

@testable import ForgeDemo
@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI
@testable import ForgeWire

/// What was used, in every state of docs/design/ios/used*.html.
@MainActor
@Suite(.serialized) struct Used {
    private static let unread = "Claude Code didn't answer in time"
    private static let days = [
        "Used in this factory", "Today, 412 thousand of 2 million tokens",
        "Wednesday, 1.2 million tokens", "Tuesday, 1.3 million tokens",
        "Monday, 890 thousand tokens",
        "needed you, 3 times today, answered in 4 min on average",
        "went wrong, 1 run failed today",
    ]
    private static let about = "All your use of Claude counts, also outside Forge."
    private static let weeks = [
        "week, 49 percent, resets Tuesday 10:00", "week, Fable, 41 percent, resets Tuesday 10:00",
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

    private var atBots: Whereabouts {
        let whereabouts = Whereabouts()
        whereabouts.tap(.bots)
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
        for setting in Setting.drawn {
            let stage = try await Stage(
                PushedScreen(session: session, place: .used, tab: .bots), of: session, setting,
                atBots, at: .used)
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

    @Test func theLimitsStandOverTheDays() async throws {
        let said = try await heard("")
        let limits = ["Your Claude limits", "session, 47 percent, resets tomorrow 01:00"] + Self.weeks
        let all = limits + [Self.about] + Self.days
        #expect(Array(said.prefix(12)) == all)
    }

    @Test func aLimitNearlyUsedAndOneReached() async throws {
        let near = StagedLink(answers: [.usageLimits: Self.limits(percent: 93, resets: Self.at(14, 5))])
        #expect(try await heard("-near", near)[1] == "session, 93 percent, nearly used, resets 14:05")
        let reached = Self.limits(percent: 100, resets: Self.at(14, 5))
        let said = try await heard(
            "-reached", StagedLink(answers: [.usageLimits: reached, .runList: Self.held]))
        #expect(said[1] == "session, 100 percent, reached, resets 14:05")
        #expect(said[4] == "Run #152 goes on by itself once the limit resets.")
    }

    @Test func limitsThatCantBeRead() async throws {
        let unread = Self.limits(unread: Self.unread, read: false)
        let said = try await heard("-unread", StagedLink(answers: [.usageLimits: unread]))
        #expect(said.prefix(4) == ["Your Claude limits", "can't be read: \(Self.unread)", Self.about, Self.days[0]])
        #expect(!said.contains("Try again"))
        let old = Self.limits(readAt: Self.at(10, 2), unread: Self.unread)
        let before = try await heard("-old", StagedLink(answers: [.usageLimits: old]))
        #expect(before[0] == "Your Claude limits · as of 10:02")
        #expect(before[4] == "can't be read now: \(Self.unread)")
    }

    @Test func withoutTheMacItsHowThingsStood() async throws {
        let old = StagedLink(answers: [.usageLimits: Self.limits(resets: Self.at(10, 43))])
        let said = try await heard("-reset-passed", old, isAway: true)
        let limits = ["Your Claude limits · as of 10:41", "session, its reset has passed"] + Self.weeks
        #expect(Array(said[1...4]) == limits)
    }

    /// Until the first is there, nothing stands for the second.
    @Test func aFirstReadIsWaitedFor() async throws {
        let link = StagedLink(held: [.usageSummary, .usageLimits])
        let session = Session(link: link, clock: .demo(), grace: .zero)
        session.start()
        try await until { session.shown != nil }
        for setting in Setting.drawn {
            let stage = try await Stage(
                PushedScreen(session: session, place: .used, tab: .bots), of: session, setting,
                atBots, at: .used)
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
            PushedScreen(session: session, place: .used, tab: .bots), of: session, .dark,
            atBots, at: .used)
        #expect(try await stage.heard().map(\.label).prefix(2) == ["Your Claude limits", Self.days[0]])
        link.answer(.usageLimits, Self.limits())
        try await Task.sleep(for: .seconds(2.5))
        #expect(try await stage.heard()[1].label == "session, 47 percent, resets tomorrow 01:00")
        link.answer(.usageLimits, Self.limits(percent: 48))
        try await Task.sleep(for: .seconds(2.5))
        #expect(try await stage.heard()[1].label.contains("47"), "and then not so soon")
    }

    @Test func aFailureStandsWhereTheThingWouldBe() async throws {
        let link = StagedLink()
        link.refuse(.usageSummary, "the disk is full")
        let session = try await Demo(link: link).session
        let one = try await Stage(
            PushedScreen(session: session, place: .used, tab: .bots), of: session, .dark,
            atBots, at: .used)
        await session.settled()
        let said = try await one.heard().map(\.label)
        #expect(said[5] == Self.days[0])
        #expect(Set(said[6...7]) == ["the disk is full", "Try again"])
        try one.picture().keep("used-days-unread-dark")

        // Both the same way: said once, over both.
        let words = "the disk is full"
        let other = StagedLink()
        other.refuse(.usageSummary, words)
        other.refuse(.usageLimits, words)
        let both = try await Demo(link: other).session
        let stage = try await Stage(
            PushedScreen(session: both, place: .used, tab: .bots), of: both, .dark,
            atBots, at: .used)
        await both.settled()
        let once = try await stage.heard().map(\.label)
        #expect(Set(once.prefix(2)) == [words, "Try again"] && once[2] == "Add a picture")
    }
}
