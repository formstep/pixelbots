@testable import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// What VoiceOver stops at and reads.
@MainActor
@Suite(.serialized) struct Heard {
    private func heard(
        _ tab: Tabs, _ project: String? = nil, _ change: (FactoryStore) -> Void = { _ in }
    ) async throws -> [Stage.Heard] {
        let demo = try await Demo(project: project)
        change(demo.store)
        let whereabouts = Whereabouts()
        if tab != whereabouts.tab { whereabouts.tap(tab) }
        guard let project else {
            return try await Stage(
                FirstScreen(session: demo.session, tab: tab), of: demo.session, .dark, whereabouts
            ).heard()
        }
        let place = Place.project(project)
        return try await Stage(
            PushedScreen(session: demo.session, place: place, tab: tab), of: demo.session, .dark,
            whereabouts, at: place
        ).heard()
    }

    private func labels(_ heard: [Stage.Heard], _ role: String) -> [String] {
        heard.filter { $0.role == role }.map(\.label)
    }

    /// An icon is a character of a font, in Unicode's private use, and has
    /// no name: nothing that's read may have one in it.
    @Test func noIconIsReadAsACharacter() async throws {
        var all: [Stage.Heard] = []
        for tab in [Tabs.lead, .projects, .factory] {
            all += try await heard(tab)
        }
        all += try await heard(.projects, "csv-export")
        try #require(all.count > 40)
        let chats = try await heardChats()
        for words in ["failed, run", "stopped, you stopped it", "4 wait for you", "asks to run"] {
            #expect(chats.contains { $0.label.contains(words) }, "\(words)")
        }
        all += chats
        let isPrivate = { (text: String) in
            text.unicodeScalars.contains { (0xE000...0xF8FF).contains($0.value) }
        }
        for one in all {
            #expect(!isPrivate(one.label) && !isPrivate(one.value ?? ""), "\(one.label)")
        }
        let line = SecondLine(.words("ops"), .status(Standing(.failed, "failed", .bad)))
        #expect(line.spoken == "ops, failed")
    }

    /// The chats, with their folds open and what came back.
    private func heardChats() async throws -> [Stage.Heard] {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        link.refuse(.channelPost, "try in a moment")
        _ = await demo.store.send("Once more.", to: .project("csv-export"))
        // What it had written stays, with Forge's line under it.
        let run = try #require(demo.store.runs(in: .lead).first { $0.isActive })
        _ = await demo.store.stop(run)
        await demo.session.settled()
        let places: [Place] = [
            .chat("csv-export"), .card(61), .card(62), .card(63), .bot("qa"), .old("qa"),
        ]
        var all: [Stage.Heard] = []
        for place in [nil] + places.map(Optional.some) {
            let whereabouts = Whereabouts()
            if place != nil { whereabouts.tap(.projects) }
            let screen = Group {
                if let place {
                    PushedScreen(session: demo.session, place: place, tab: .projects)
                } else {
                    FirstScreen(session: demo.session, tab: .lead)
                }
            }
            let stage = try await Stage(screen, of: demo.session, .dark, whereabouts, at: place)
            for fold in try await stage.heard() where fold.value == "closed" { fold.press() }
            all += try await stage.heard()
        }
        return all
    }

    @Test func aRowIsOneButtonThatReadsWhole() async throws {
        let projects = try await heard(.projects)
        // Nothing else is heard: not the dot, not the hint twice.
        #expect(
            projects.map(\.label) == [
                "Projects", "shop, 2 cards left",
                "csv-export, asks you, 3 cards left, new messages",
                "order-search, Find an order by its customer", "4 quiet projects",
                "Add a picture", "Send", "Ask Travis, or another bot with @", "", "Travis",
                "Projects", "Factory",
            ])
        #expect(labels(projects, "AXHeading") == ["Projects"])
        #expect(labels(projects, "AXTextField") == ["Ask Travis, or another bot with @"])
        #expect(labels(projects, "AXButton").count == 9)

        let project = try await heard(.projects, "csv-export")
        #expect(
            project.prefix(2).map(\.label) == [
                "Customers can export their orders as CSV, so that their bookkeeping opens them "
                    + "without work by hand. Semicolons, not commas. Opens its instructions.",
                "Chat, Travis: I put it on #61. #62 and #63 aren't touched by it., new messages",
            ])
        #expect(project.prefix(2).allSatisfy { $0.role == "AXButton" })
        #expect(
            labels(project, "AXHeading")
                == ["Backlog 0", "Ready 1", "In progress 2", "Review 0", "Done 1"])
        #expect(
            labels(project, "AXButton").contains(
                "#63 Document the CSV columns, developer, waits for #61"))

        let shop = labels(try await heard(.projects, "shop"), "AXButton")
        #expect(shop.contains("#65 Audit session cookies, no bot yet"))
        #expect(shop.contains("#64 Rotate JWT signing keys, Travis"))

        let factory = try await heard(.factory)
        #expect(
            labels(factory, "AXButton").contains(
                "The docs site shows a 404 on /export. Find out why., ops, working, 2 min"))
        #expect(
            factory.map(\.label).contains("Tokens today, 412 thousand of 2 million"))
    }

    @Test func theTabsAreATabBarWithTheOneInFrontChosen() async throws {
        for tab in Tabs.allCases {
            let heard = try await heard(tab)
            let bar = try #require(heard.first { $0.role == "AXTabGroup" })
            let tabs = heard.filter { $0.role == "AXButton" && bar.frame.contains($0.frame) }
            #expect(tabs.map(\.label) == ["Travis", "Projects", "Factory"])
            #expect(tabs.map(\.isSelected) == Tabs.allCases.map { $0 == tab })
            #expect(tabs.allSatisfy { $0.frame.size == CGSize(width: 64, height: 44) })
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
        let heard = try await Stage(FirstScreen(session: session, tab: .lead), of: session).heard()
        let labels = heard.map(\.label)
        #expect(!labels.contains { $0.contains("•") }, "\(labels)")
        #expect(labels.contains("1. ") && labels.contains("2. "), "\(labels)")
    }

    /// The dot says something new in the lead's chat, which is in view while
    /// its tab is in front.
    @Test(arguments: ["all", "@lead"])
    func theLeadsTabSaysWhatIsNew(place: String) async throws {
        let news = { @MainActor (store: FactoryStore) in
            let event = EventRecord(
                seq: 9_000, factory: "acme", kind: "message.posted", subject: "channel:\(place)")
            store.take(event, isShown: true)
        }
        for tab in Tabs.allCases {
            let says = try await heard(tab, nil, news).contains { $0.label == "Travis, new messages" }
            #expect(says == (tab != .lead), "\(tab)")
        }
    }

    @Test func theBarsButtonsSayWhatTheyAre() async throws {
        let session = try await Demo().session
        let mark = try await Stage(WaitingMark(count: 4) {}, of: session).heard()
        #expect(mark.map(\.label) == ["4 wait for you"])
        #expect(
            FactoryMenu.spoken("acme", waitsElsewhere: true)
                == "Factory acme, asks wait in another factory. Factories and settings")
        #expect(
            FactoryMenu.spoken("acme", waitsElsewhere: false)
                == "Factory acme. Factories and settings")
    }

    /// 70 with a second line and 46 without, whichever spark or symbol
    /// stands in it: a taller one pushed its line down and made the space
    /// between rows uneven.
    @Test func everyRowIsAsHighAsTheNext() async throws {
        for one in try await heard(.projects) where one.role == "AXButton" && one.frame.minX == 20 {
            let isMore = one.label == "4 quiet projects"
            #expect(one.frame.height == (isMore ? 44 : 70), "\(one.label)")
        }
        // The head of a project is two lines in a tap's height, 8 over the
        // chat's row, and the cards are rows like any other.
        let page = try await heard(.projects, "csv-export")
            .filter { $0.role == "AXButton" && $0.frame.minX == 20 }
        #expect(page[0].frame.height == Space.tap)
        #expect(page[1].frame.minY - page[0].frame.maxY == Space.s)
        #expect(page[1...].allSatisfy { $0.frame.height == 70 }, "\(page.map(\.frame.height))")
        let measure = { (lead: Lead) in
            let row = Row {
                LeadView(lead: lead)
            } main: {
                RowText(title: Text(verbatim: "ops"))
            } tail: {
            }
            return NSHostingView(rootView: row).fittingSize.height
        }
        let looks = Sparks(bots: (0..<20).map { "bot\($0)" })
        for number in 0..<20 {
            let look = looks["bot\(number)"]
            #expect(measure(.spark(Spark(look: look))) == 46, "\(String(describing: look))")
            #expect(measure(.spark(Spark(look: look, works: true))) == 46)
        }
        for lead in [Lead.project, .none, .symbol(.failed, .bad), .symbol(.noBot, .muted)] {
            #expect(measure(lead) == 46, "\(lead)")
        }
    }
}
