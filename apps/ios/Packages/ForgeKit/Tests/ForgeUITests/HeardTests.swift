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
        all += try await heard(.projects, "shop")
        try #require(all.count > 40)
        let chats = try await heardChats()
        for words in ["failed, run", "stopped, you stopped it", "asks to run"] {
            #expect(chats.contains { $0.label.contains(words) }, "\(words)")
        }
        all += chats
        let isPrivate = { (text: String) in
            text.unicodeScalars.contains { (0xE000...0xF8FF).contains($0.value) }
        }
        for one in all {
            #expect(!isPrivate(one.label) && !isPrivate(one.value ?? ""), "\(one.label)")
        }
        let line = SecondLine(.words("qa"), .status(Standing(.failed, "failed", .bad)))
        #expect(line.spoken == "qa, failed")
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
            .factorysChat, .chat("shop"), .card(83), .card(85), .card(86), .card(88), .bot("qa"),
            .old("qa"), .activity,
        ]
        var all: [Stage.Heard] = []
        for place in places {
            let whereabouts = Whereabouts()
            whereabouts.tap(.projects)
            let screen = PushedScreen(session: demo.session, place: place, tab: .projects)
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
                "Projects", "shop, asks you, 8 cards left, new messages",
                "checkout, asks you, 2 cards left", "mobile till, 2 cards left",
                "4 quiet projects", "Add a picture", "Send",
                "Write to lead, or to another bot with @", "", "Waiting, 3", "Projects", "Bots",
            ])
        #expect(labels(projects, "AXHeading") == ["Projects"])
        #expect(labels(projects, "AXTextField") == ["Write to lead, or to another bot with @"])
        #expect(labels(projects, "AXButton").count == 9)

        let project = try await heard(.projects, "shop")
        #expect(
            project.first?.label
                == "Chat, lead: qa checks exactly that on #85., new messages")
        #expect(project.first?.role == "AXButton")
        #expect(
            labels(project, "AXHeading").prefix(4)
                == ["Ready 3", "In progress 4", "Review 1", "Backlog 11"])
        #expect(
            labels(project, "AXButton").contains(
                "#88 Tax rates for 2026, developer, waits for #83"))

        let bots = labels(try await heard(.bots), "AXButton")
        #expect(bots.contains("developer, card 84, Retry a failed payment, failed"))
        #expect(bots.contains("reviewer, card 80, Refund a part of an order, finished"))
        #expect(bots.contains("lead, Plans the work and writes the cards"))

        let bot = try await heard(at: .bot("developer"), .bots)
        #expect(labels(bot, "AXHeading").prefix(2) == ["developer", "shop"])
        #expect(
            labels(bot, "AXButton").contains(
                "#83 Semicolons, not commas, working, 5 min, "
                    + "The export writes semicolons now. The tests for the import are next."))
        #expect(labels(bot, "AXTextField") == ["Write to developer"])
    }

    @Test func theTabsAreATabBarWithTheOneInFrontChosen() async throws {
        for tab in Tabs.allCases {
            let heard = try await heard(tab)
            let bar = try #require(heard.first { $0.role == "AXTabGroup" })
            let tabs = heard.filter { $0.role == "AXButton" && bar.frame.contains($0.frame) }
            #expect(tabs.map(\.label) == ["Waiting, 3", "Projects", "Bots"])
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
        let heard = try await Stage(PushedScreen(session: session, place: .factorysChat, tab: .bots), of: session).heard()
        let labels = heard.map(\.label)
        #expect(!labels.contains { $0.contains("•") }, "\(labels)")
        #expect(labels.contains("1. ") && labels.contains("2. "), "\(labels)")
    }

    /// The dot says something new in the factory's chat. On its own tab the
    /// chat's row has it.
    @Test(arguments: ["all", "@lead"])
    func theBotsTabSaysWhatIsNew(place: String) async throws {
        let news = { @MainActor (store: FactoryStore) in
            let event = EventRecord(
                seq: 9_000, factory: "acme", kind: "message.posted", subject: "channel:\(place)")
            store.take(event, isShown: true)
        }
        for tab in Tabs.allCases {
            let labels = try await heard(tab, nil, news).map(\.label)
            #expect(labels.contains("Bots, new messages") == (tab != .bots), "\(tab)")
            let isOnRow = labels.contains { $0.hasPrefix("Chat, ") && $0.hasSuffix(", new messages") }
            #expect(isOnRow == (tab == .bots), "\(tab)")
        }
    }

    @Test func theBarsButtonSaysWhatItOpens() {
        #expect(
            FactoryMenu.spoken("acme", waitsElsewhere: true, hasSettings: true)
                == "Factory acme, asks wait in another factory. Its activity, what was used, factories and settings")
        #expect(
            FactoryMenu.spoken("acme", waitsElsewhere: false, hasSettings: true)
                == "Factory acme. Its activity, what was used, factories and settings")
        #expect(
            FactoryMenu.spoken("acme", waitsElsewhere: false, hasSettings: false)
                == "Factory acme. Its activity, what was used and factories")
        #expect(
            FactoryMenu.spoken("acme", waitsElsewhere: false, hasSettings: false, pairsAgain: true)
                == "Factory acme. Its activity, what was used, factories and pairing again")
        #expect(
            FactoryMenu.spoken("acme", waitsElsewhere: false, hasSettings: true, pairsAgain: true)
                == "Factory acme. Its activity, what was used, factories, settings and pairing again")
    }

    /// 70 with a second line, which a row with a face always has, and 46
    /// without, whichever face or symbol stands in it: a taller one pushed its line down and made the space
    /// between rows uneven.
    @Test func everyRowIsAsHighAsTheNext() async throws {
        for one in try await heard(.projects) where one.role == "AXButton" && one.frame.minX == 20 {
            let isMore = one.label == "4 quiet projects"
            #expect(one.frame.height == (isMore ? 44 : 70), "\(one.label)")
        }
        // The chat's row begins a project, and the cards are rows like it.
        let page = try await heard(.projects, "shop")
            .filter { $0.role == "AXButton" && $0.frame.minX == 20 }
        for one in page {
            let isMore = one.label.hasPrefix("Show all")
            #expect(one.frame.height == (isMore ? 44 : 70), "\(one.label)")
        }
        for one in try await heard(.bots) where one.role == "AXButton" && one.frame.minX == 20 {
            #expect(one.frame.height == 70, "\(one.label)")
        }
        let measure = { (lead: Lead, second: SecondLine?) in
            let row = Row {
                LeadView(lead: lead)
            } main: {
                RowText(title: Text(verbatim: "qa"), second: second)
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
