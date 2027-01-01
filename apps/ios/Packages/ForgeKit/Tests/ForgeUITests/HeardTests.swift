import ForgeWire
import SwiftUI
import Testing
@testable import ForgeStore
@testable import ForgeUI

/// VoiceOver follows the three places, not the removed conversation list.
@MainActor @Suite(.serialized) struct Heard {
    private func stage(_ demo: Demo, _ tab: Tabs, place: Place? = nil) async throws -> Stage {
        let at = Whereabouts()
        at.tap(tab)
        at.questions(in: demo.store).later()
        if let place {
            return try await Stage(PushedScreen(session: demo.session, place: place, tab: tab),
                of: demo.session, .dark, at, at: place)
        }
        return try await Stage(FirstScreen(session: demo.session, tab: tab), of: demo.session, .dark, at)
    }

    @Test func noIconIsReadAsACharacter() async throws {
        let demo = try await Demo()
        var all: [Stage.Heard] = []
        for tab in Tabs.allCases { all += try await stage(demo, tab).heard() }
        for place in [Place.project("shop"), .card(83), .bot("backend-developer"), .ask(41)] {
            all += try await stage(demo, .projects, place: place).heard()
        }
        #expect(!all.isEmpty)
        for one in all {
            for text in [one.label, one.value ?? ""] {
                #expect(!text.unicodeScalars.contains { (0xE000...0xF8FF).contains($0.value) }, "\(one.label)")
            }
        }
    }

    @Test func theTabsAreATabBarWithTheOneInFrontChosen() async throws {
        let demo = try await Demo()
        for tab in Tabs.allCases {
            let heard = try await stage(demo, tab).heard()
            let bar = try #require(heard.first { $0.role == "AXTabGroup" })
            let tabs = heard.filter { $0.role == "AXButton" && bar.frame.contains($0.frame) }
            #expect(tabs.map(\.label) == ["Chat, 3", "Projects", "Bots"])
            #expect(tabs.map(\.isSelected) == Tabs.allCases.map { $0 == tab })
            #expect(tabs.allSatisfy { $0.frame.size == CGSize(width: 64, height: 44) })
        }
    }

    @Test func theTabsRemainOnPushedPages() async throws {
        let demo = try await Demo()
        for place in [Place.project("shop"), .quiet, .card(83), .bot("backend-developer")] {
            let heard = try await stage(demo, .projects, place: place).heard()
            #expect(heard.contains { $0.role == "AXTabGroup" }, "\(place)")
            #expect(!heard.contains { $0.role == "AXTextField" })
        }
    }

    @Test func theTabsGoWhileYouWrite() async throws {
        let demo = try await Demo()
        let stage = try await stage(demo, .chats)
        #expect(try await stage.heard().contains { $0.role == "AXTabGroup" })
        try await stage.write()
        #expect(try await !stage.heard().contains { $0.role == "AXTabGroup" })
        try stage.putAway()
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.role == "AXTabGroup" })
    }

    @Test func aTapOnATabGoesThere() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.questions(in: demo.store).later()
        let stage = try await Stage(FirstScreen(session: demo.session, tab: .chats), of: demo.session, .dark, at)
        for (label, tab) in [("Projects", Tabs.projects), ("Bots", .bots), ("Chat, 3", .chats)] {
            try #require(try await stage.heard().first { $0.label == label }).press()
            #expect(at.tab == tab)
        }
    }

    @Test func aListIsHeardWithoutItsBullets() async throws {
        let demo = try await Demo(link: StagedLink(answers: [
            .channelHistory: #"""
            [{"seq":1,"id":"m","channel":"all","ts_ms":1798109000000,"author":"lead",
              "author_kind":"bot","approval":null,"text":"- One\n  - Two\n\n1. First\n2. Second"}]
            """#, .approvalList: "[]", .runList: "[]"], isWriting: false))
        let labels = try await stage(demo, .chats).heard().map(\.label)
        #expect(!labels.contains { $0.contains("•") })
        #expect(labels.contains("1. ") && labels.contains("2. "))
    }
}
