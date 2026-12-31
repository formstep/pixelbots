import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI
@testable import ForgeWire

/// The projects, and one of them with its chat, its cards and its
/// instructions.
extension Pictures {
    /// Pushed from the projects: its title is in the bar, and its first row
    /// starts right under that.
    @Test func theQuietProjectsAreAPageOfTheirOwn() async throws {
        let session = try await Demo().session
        for setting in Setting.drawn {
            let stage = try await Stage(
                PushedScreen(session: session, place: .quiet, tab: .projects), of: session, setting,
                at(.projects), at: .quiet)
            let heard = try await stage.heard()
            let rows = heard.filter { $0.role == "AXButton" && $0.frame.minX == Space.margin }
            #expect(
                rows.first?.label
                    == "csv import, 18 December, Shops bring their orders from another system")
            #expect(rows.first?.frame.minY == setting.head + Stage.bar - Stage.statusBar)
            if setting.size == .large {
                #expect(rows.map(\.frame.height) == [70, 70, 70, 70], "\(setting.name)")
            }
            let drawn = try stage.picture()
            expectOneLine(drawn, setting, .projects)
            try drawn.keep("projects-quiet-\(setting.name)")
        }
    }

    /// Its last one can wake while the page is open.
    @Test func thePageOfQuietProjectsSaysWhenNoneIs() async throws {
        let session = try await Demo(factory: "notes-app").session
        for setting in Setting.all {
            let stage = try await Stage(
                PushedScreen(session: session, place: .quiet, tab: .projects), of: session, setting,
                at(.projects), at: .quiet)
            #expect(try await stage.heard().first?.label == "No project is quiet now.")
            try stage.picture().keep("projects-none-quiet-\(setting.name)")
        }
    }

    @Test func aLongProjectEndsWithShowAll() async throws {
        let card = { (number: Int, column: String, title: String, bot: String, more: String) in
            """
            {"number": \(number), "column": "\(column)", "place": null,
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
        let columns = ["backlog", "in_progress", "review", "done"].map {
            "{\"column\": \"\($0)\", \"starts\": []}"
        }
        let going = [card(72, "in_progress", "Invoice PDF", "designer", "")]
        let later = (101...123).map { card($0, "backlog", "Later", "qa", "") }
        let link = StagedLink(answers: [
            .boardShow: """
            {"columns": [\(columns.joined(separator: ","))],
             "cards": [\((later + going + done).joined(separator: ","))]}
            """
        ])
        let session = try await Demo(link: link).session
        for setting in Setting.all {
            let stage = try await stage(.shop, session, setting)
            let top = try await stage.heard().map(\.label)
            try stage.picture().keep("project-long-\(setting.name)")
            if setting.size == .large {
                #expect(top.contains("Backlog 23") && top.contains("Show all 23"))
                #expect(top.count { $0.hasSuffix(" Later, qa") } == 5)
            }
            try await stage.scroll()
            let heard = try await stage.heard()
            #expect(heard.contains { $0.label == "Show all 37" })
            try stage.picture().keep("project-long-end-\(setting.name)")
        }
    }

    /// It can be deleted on the Mac while its page is open.
    @Test func aProjectThatsGoneSaysSo() async throws {
        let demo = try await Demo()
        for setting in Setting.all {
            let stage = try await stage(.project("refunds"), demo.session, setting)
            let heard = try await stage.heard()
            #expect(heard.first?.label == "refunds isn't there any more.")
            #expect(!heard.contains { $0.label == "Chat" || $0.label == "Try again" })
            try stage.picture().keep("project-gone-\(setting.name)")
        }
    }

    /// Its chat and a card of it are open while it's deleted on the Mac.
    @Test(arguments: [
        (Scene(name: "page", tab: .projects, place: .project("mobile till")), "mobile till isn't there any more."),
        (Scene(name: "chat", tab: .projects, place: .chat("mobile till")), "mobile till isn't there any more."),
        (Scene(name: "card", tab: .projects, place: .card(44)), "Card #44 isn't there any more."),
    ])
    func whatShowsAProjectSaysThatItWasDeleted(_ scene: Scene, _ words: String) async throws {
        let demo = try await Demo()
        for setting in [Setting.dark, .light] {
            let stage = try await stage(scene, demo.session, setting)
            if setting.scheme == .dark {
                #expect(try await !stage.heard().contains { $0.label == words })
                #expect(await demo.store.delete(.project("mobile till")) == nil)
                try await until { demo.store.project("mobile till") == nil }
                await demo.session.settled()
                try await stage.settle()
            }
            let heard = try await stage.heard()
            #expect(heard.contains { $0.label == words }, "\(heard.map(\.label))")
            #expect(!heard.contains { $0.label == "Try again" })
            let prompts = heard.filter { $0.role == "AXTextField" }.map(\.label)
            #expect(prompts == ["Write to lead, or to another bot with @"])
            try stage.picture().keep("project-deleted-\(scene.name)-\(setting.name)")
        }
    }

    /// What you write where something was goes to the factory's chat, and
    /// the line over the prompt says so.
    @Test(arguments: [
        Scene(name: "page", tab: .projects, place: .project("mobile till")),
        Scene(name: "chat", tab: .projects, place: .chat("mobile till")),
        Scene(name: "card", tab: .projects, place: .card(44)),
    ])
    func whatYouWriteWhereAProjectWasIsntLost(_ scene: Scene) async throws {
        let demo = try await Demo()
        #expect(await demo.store.delete(.project("mobile till")) == nil)
        try await until { demo.store.project("mobile till") == nil }
        await demo.session.settled()
        let whereabouts = at(scene.tab)
        whereabouts.draft = "Where did it go?"
        let stage = try await Stage(
            PushedScreen(session: demo.session, place: scene.place!, tab: scene.tab), of: demo.session, .dark,
            whereabouts, at: scene.place)
        let send = try #require(try await stage.heard().first { $0.label == "Send" })
        send.press()
        try await Task.sleep(for: .milliseconds(300))
        #expect(whereabouts.draft.isEmpty)
        let heard = try await stage.heard().map(\.label)
        #expect(heard.contains { $0.contains("factory's chat") }, "\(heard)")
        demo.store.show([.chat(.lead)])
        try await until { demo.store.chat(.lead).messages.contains { $0.text == "Where did it go?" } }
    }

    /// At the accessibility sizes what was said keeps three lines, and at the
    /// others one.
    @Test func aProjectsChatLeavesRoomForItsCards() async throws {
        let link = StagedLink(answers: [
            .channelHistory: """
            [{"seq": 1, "id": "m", "channel": "shop", "ts_ms": 1, "author": "you", "author_kind": "you", "approval": null,
              "text": "\(String(repeating: "Long words of yours ", count: 40))"}]
            """
        ])
        let session = try await Demo(link: link).session
        for setting in Setting.drawn {
            let chat = try await stage(.shop, session, setting).heard()[0]
            let measures = Measures(setting.size)
            let isLarge = setting.size.isAccessibilitySize
            #expect(chat.frame.minY == setting.head + Stage.bar - Stage.statusBar, "\(setting.name)")
            let second = chat.frame.height - 2 * Space.m - measures.line - Space.xs
            let lines = second / measures.subheadline.line
            // A Mac's lines are a little off a phone's.
            #expect(lines.rounded() == (isLarge ? 3 : 1), "\(setting.name): \(lines)")
        }
    }

    /// The last thing on a project's page, and a sheet with all of it.
    @Test func aProjectsInstructionsAreShownWhole() async throws {
        let demo = try await Demo()
        let project = try #require(demo.store.project("shop"))
        let end = try await stage(.shop, demo.session, .dark)
        // Told once that something listens, it says where things are now.
        _ = try await end.heard()
        try await end.scroll()
        let last = try await end.heard().last { $0.role == "AXButton" && $0.frame.minX == Space.margin }
        #expect(
            last?.label.hasPrefix("About. The shop's orders, payments and receipts") == true
                && last?.label.hasSuffix("Opens its instructions.") == true, "\(last?.label ?? "")")
        for setting in Setting.drawn {
            let about = ScrollView {
                About(project: project, leader: demo.store.leader).padding(Space.margin)
            }
            let stage = try await Stage(about, of: demo.session, setting, at(.projects), at: .quiet)
            let heard = try await stage.heard()
            #expect(
                heard.map(\.label) == [
                    "The shop's orders, payments and receipts, and the till that goes with it.",
                    "Amounts are in cents, never in floats.",
                    "A file for bookkeeping has semicolons, not commas.",
                    "bots, lead, developer, mobile, qa, reviewer, designer",
                    "in, the folder shop on your Mac",
                    "These are the project's instructions: every bot follows them here. "
                        + "Write to lead to change them.",
                ])
            try stage.picture().keep("project-about-\(setting.name)")
        }
    }

    /// At the largest text a count goes under a row's words. An unread dot
    /// says nothing on a line of its own: it stays at the end of the first.
    @Test func anUnreadDotStaysOnTheFirstLineAtTheLargestText() async throws {
        let session = try await Demo().session
        let stage = try await stage(.projects, session, .largest)
        let row = try #require(
            try await stage.heard().first { $0.label.hasSuffix("8 cards left, new messages") })
        let drawn = try stage.picture()
        let line = Measures(.accessibility3).line
        let dot = CGRect(
            x: row.frame.maxX - Fixed.unread, y: row.frame.minY + Space.m, width: Fixed.unread,
            height: line)
        #expect(drawn.has(.text, in: dot))
    }
}
