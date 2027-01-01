@testable import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// What VoiceOver stops at and reads.
@MainActor
@Suite(.serialized) struct Heard {
    /// So high that all of a list is on the screen.
    private static let whole = Setting.dark.with { $0.screen.height = 1_400 }

    private func heard(
        _ tab: Tabs, _ project: String? = nil, _ setting: Setting = .dark
    ) async throws -> [Stage.Heard] {
        let demo = try await Demo(project: project)
        let whereabouts = Whereabouts()
        if tab != whereabouts.tab { whereabouts.tap(tab) }
        guard let project else {
            return try await Stage(
                FirstScreen(session: demo.session, tab: tab), of: demo.session, setting, whereabouts
            ).heard()
        }
        return try await heard(at: .project(project), tab, demo)
    }

    private func heard(
        at place: Place, _ tab: Tabs, _ demo: Demo? = nil
    ) async throws -> [Stage.Heard] {
        var its = demo
        if its == nil { its = try await Demo() }
        let session = try #require(its).session
        let whereabouts = Whereabouts()
        if tab != whereabouts.tab { whereabouts.tap(tab) }
        return try await Stage(
            PushedScreen(session: session, place: place, tab: tab), of: session, .dark, whereabouts,
            at: place
        ).heard()
    }

    private func labels(_ heard: [Stage.Heard], _ role: String) -> [String] {
        heard.filter { $0.role == role }.map(\.label)
    }

    /// An icon is a character of a font, in Unicode's private use, and has
    /// no name: nothing that's read may have one in it.
    @Test func noIconIsReadAsACharacter() async throws {
        var all: [Stage.Heard] = []
        for tab in Tabs.allCases {
            all += try await heard(tab)
        }
        all += try await heard(.chats, "shop")
        try #require(all.count > 40)
        let chats = try await heardChats()
        for words in ["failed, 09:58", "stopped, you stopped it", "asks to run"] {
            #expect(chats.contains { $0.label.contains(words) }, "\(words)")
        }
        all += chats
        let isPrivate = { (text: String) in
            text.unicodeScalars.contains { (0xE000...0xF8FF).contains($0.value) }
        }
        for one in all {
            #expect(!isPrivate(one.label) && !isPrivate(one.value ?? ""), "\(one.label)")
        }
        let line = SecondLine(.words("tester"), .status(Standing(.failed, "failed", .bad)))
        #expect(line.spoken == "tester, failed")
    }

    /// The chats, with their folds open and what came back.
    private func heardChats() async throws -> [Stage.Heard] {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        link.refuse(.channelPost, "try in a moment")
        _ = await demo.store.send("Once more.", to: .project("shop"))
        // What it had written stays, with Forge's line under it.
        let run = try #require(demo.store.runs(in: .card(86)).first { $0.isActive })
        _ = await demo.store.stop(run)
        await demo.session.settled()
        let places: [Place] = [
            .factorysChat, .chat("shop"), .card(83), .card(85), .card(86), .card(88), .bot("tester"),
            .bot("backend-developer"), .old("tester"), .ask(41), .ask(42), .ask(43),
        ]
        var all: [Stage.Heard] = []
        for place in places {
            let whereabouts = Whereabouts()
            whereabouts.tap(.chats)
            let screen = PushedScreen(session: demo.session, place: place, tab: .chats)
            let stage = try await Stage(screen, of: demo.session, .dark, whereabouts, at: place)
            for fold in try await stage.heard() where fold.value == "closed" { fold.press() }
            all += try await stage.heard()
        }
        return all
    }

    @Test func aRowIsOneButtonThatReadsWhole() async throws {
        let chats = try await heard(.chats, nil, Self.whole)
        // Nothing else is heard: not the dot, not the pin, not the hint twice.
        // The lead is the first row, and isn't said again among the bots.
        let says =
            "Yes. It touches the till and the checkout, so I'd make it a project of its own, gift cards: designer first, backend-developer after."
        let wanted: [String] = [
            "lead, pinned, lead: \(says), 10:33",
            "shop, needs you, 8 cards left, 10:31, new messages",
            "checkout, needs you, 2 cards left, 10:38", "mobile till, 2 cards left, yesterday",
            "4 quiet projects", "Bots", "backend-developer, card 84, Retry a failed payment, failed",
            "mobile, card 86, Pair on the same network, working",
            "tester, card 85, Check the file in Excel, needs you",
            "code-reviewer, card 80, Refund a part of an order, finished",
            "designer, card 40, Apple Pay on the web, needs you",
            "Write to lead, or to another bot with @", "Talk", "Send",
            "", "Chats", "Waiting, 3", "Results", "Activity", "Used",
        ]
        #expect(chats.map(\.label) == wanted)
        #expect(labels(chats, "AXHeading") == ["Bots"])
        #expect(labels(chats, "AXTextField") == ["Write to lead, or to another bot with @"])
        // Ten rows, each one button, the prompt's two and the five tabs.
        #expect(labels(chats, "AXButton").count == 17)

        let project = try await heard(.chats, "shop")
        #expect(
            labels(project, "AXHeading").prefix(4)
                == ["Ready 3", "In progress 4", "Review 1", "Backlog 11"])
        #expect(
            labels(project, "AXButton").contains(
                "Tax rates for 2026, backend-developer, waits for #83"))

        let bot = try await heard(at: .bot("backend-developer"), .chats)
        #expect(labels(bot, "AXHeading").prefix(2) == ["backend-developer", "shop"])
        #expect(
            labels(bot, "AXButton").contains(
                "Semicolons, not commas, working, 5 min, "
                    + "The export writes semicolons now. The tests for the import are next."))
        #expect(labels(bot, "AXTextField") == ["Write to backend-developer"])
    }

    @Test func theTabsAreATabBarWithTheOneInFrontChosen() async throws {
        for tab in Tabs.allCases {
            let heard = try await heard(tab)
            let bar = try #require(heard.first { $0.role == "AXTabGroup" })
            let tabs = heard.filter { $0.role == "AXButton" && bar.frame.contains($0.frame) }
            #expect(tabs.map(\.label) == ["Chats", "Waiting, 3", "Results", "Activity", "Used"])
            #expect(tabs.map(\.isSelected) == Tabs.allCases.map { $0 == tab })
            #expect(tabs.allSatisfy { $0.frame.size == CGSize(width: 64, height: 44) })
        }
    }

    /// A pushed screen has the way back instead, and an ask's answers or a
    /// prompt have its foot.
    @Test func theTabsAreOnATabsFirstScreenOnly() async throws {
        let demo = try await Demo()
        let places: [Place] = [
            .factorysChat, .chat("shop"), .project("shop"), .quiet, .card(83), .ask(41),
            .bot("backend-developer"),
        ]
        for place in places {
            let heard = try await heard(at: place, .chats, demo)
            #expect(!heard.contains { $0.role == "AXTabGroup" }, "\(place)")
            #expect(!heard.contains { $0.label == "Results" }, "\(place)")
        }
    }

    /// While you write on Chats the keyboard has their place.
    @Test func theTabsGoWhileYouWrite() async throws {
        let session = try await Demo().session
        let stage = try await Stage(FirstScreen(session: session, tab: .chats), of: session)
        #expect(try await stage.heard().contains { $0.role == "AXTabGroup" })
        try await stage.write()
        #expect(try await !stage.heard().contains { $0.role == "AXTabGroup" })
        try stage.putAway()
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.role == "AXTabGroup" })
    }

    /// Another tab comes to the front, and the one in front goes to its top.
    @Test func aTapOnATabGoesThere() async throws {
        let session = try await Demo().session
        let whereabouts = Whereabouts()
        let stage = try await Stage(
            FirstScreen(session: session, tab: .chats), of: session, .narrow, whereabouts)
        let find = { (label: String) in
            try #require(try await stage.heard().first { $0.label.hasPrefix(label) }, "\(label)")
        }
        let top = try await find("lead, pinned").frame.minY
        #expect(try await stage.scroll(by: 60) == 60)
        #expect(try await find("lead, pinned").frame.minY == top - 60)
        try await find("Chats").press()
        try await stage.settle()
        #expect(try await find("lead, pinned").frame.minY == top)
        #expect(whereabouts.tab == .chats)
        for (label, tab) in [("Used", Tabs.used), ("Waiting, 3", .waiting), ("Chats", .chats)] {
            try await find(label).press()
            #expect(whereabouts.tab == tab)
        }
    }

    /// A list's bullet says nothing; which step it is does. A Mac's tree has
    /// no words that can be selected, so the items' own aren't here.
    @Test func aListIsHeardWithoutItsBullets() async throws {
        let link = StagedLink(answers: [
            .channelHistory: #"""
            [{"seq": 1, "id": "m", "channel": "all", "ts_ms": 1798109000000, "author": "lead",
              "author_kind": "bot", "approval": null,
              "text": "- One\n  - Two\n\n1. First\n2. Second"}]
            """#
        ], isWriting: false)
        let session = try await Demo(link: link).session
        let heard = try await Stage(PushedScreen(session: session, place: .factorysChat, tab: .chats), of: session).heard()
        let labels = heard.map(\.label)
        #expect(!labels.contains { $0.contains("•") }, "\(labels)")
        #expect(labels.contains("1. ") && labels.contains("2. "), "\(labels)")
    }


    /// Results come over the Mac app's own link only. A phone's says so, and
    /// asks for none.
    @Test func overAPhonesLinkResultsAreInTheMacApp() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        let heard = try await Stage(
            FirstScreen(session: demo.session, tab: .results), of: demo.session).heard()
        let says = "Results need a newer Forge on your Mac. Until then they're in the Mac app."
        #expect(heard.contains { $0.label == says }, "\(heard.map(\.label))")
        #expect(!heard.contains { $0.label.hasPrefix("Tried by") || $0.label == "Try again" })
        await demo.session.settled()
        #expect(!link.calls.contains { $0.rawValue.hasPrefix("result") })
        #expect(demo.store.shelf.results.value == nil && demo.store.shelf.results.problem == nil)
    }

    /// Each opens its card, and says in a sentence what's different now.
    @Test func aResultSaysWhatsDifferentAndWhatItsBotTried() async throws {
        let demo = try await Demo()
        let whereabouts = Whereabouts()
        whereabouts.tap(.results)
        let stage = try await Stage(
            FirstScreen(session: demo.session, tab: .results), of: demo.session,
            .dark.with { $0.screen.height = 3_000 }, whereabouts)
        let heard = try await stage.heard()
        let results = try #require(demo.store.shelf.results.value)
        try #require(!results.isEmpty)
        for result in results {
            let sentence = "\(result.bot) shows \(result.title). \(result.words)"
            #expect(heard.filter { $0.label == sentence }.map(\.role) == ["AXButton"], "\(heard.map(\.label))")
        }
        let tried = heard.filter { $0.label == "Tried by backend-developer" }
        #expect(tried.count == results.count { !$0.tried.isEmpty && $0.bot == "backend-developer" })
        #expect(!tried.isEmpty && tried.allSatisfy { $0.role == "AXHeading" })
        let first = try #require(results.first)
        heard.first { $0.label.hasPrefix("\(first.bot) shows \(first.title).") }?.press()
        #expect(whereabouts.open == [.results: [.card(first.card)]])
    }

    @Test func theBarsButtonSaysWhatItOpens() {
        #expect(
            FactoryMenu.spoken("acme", waitsElsewhere: true)
                == "Factory acme, asks wait in another factory. Factories and settings")
        #expect(
            FactoryMenu.spoken("acme", waitsElsewhere: false)
                == "Factory acme. Factories and settings")
        #expect(
            FactoryMenu.spoken("acme", waitsElsewhere: false, pairsAgain: true)
                == "Factory acme. Factories, settings and pairing again")
    }

    /// The chats and the bots are rows of one height, and a card's is 70 with
    /// a second line and 46 without, whichever face or symbol stands in it: a
    /// taller one pushed its line down and made the space between rows uneven.
    @Test func everyRowIsAsHighAsTheNext() async throws {
        let chats = try await heard(.chats, nil, Self.whole)
        let rows = chats.filter { $0.role == "AXButton" && $0.frame.minX == 20 }
        #expect(rows.count == 9, "\(rows.map(\.label))")
        #expect(Set(rows.map(\.frame.height)).count == 1, "\(rows.map(\.frame.height))")
        #expect(chats.first { $0.label == "4 quiet projects" }?.frame.height == 44)
        let page = try await heard(.chats, "shop")
            .filter { $0.role == "AXButton" && $0.frame.minX == 20 }
        try #require(!page.isEmpty)
        for one in page {
            let isMore = one.label.hasPrefix("Show all")
            #expect(one.frame.height == (isMore ? 44 : 70), "\(one.label)")
        }
        let measure = { (lead: Lead, second: SecondLine?) in
            let row = Row {
                LeadView(lead: lead)
            } main: {
                RowText(title: Text(verbatim: "tester"), second: second)
            } tail: {
            }
            return NSHostingView(rootView: row).fittingSize.height
        }
        for shape in FaceShape.allCases {
            let lead = Lead.face(Look(shape: shape, hue: .sky))
            #expect(measure(lead, SecondLine(.words("Tests it"))) == 70, "\(shape)")
        }
        for lead in [Lead.project, .none, .symbol(.failed, .bad), .symbol(.noBot, .muted)] {
            #expect(measure(lead, nil) == 46, "\(lead)")
        }
    }
}
