import ForgeText
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// What VoiceOver stops at and reads.
@MainActor
@Suite(.serialized) struct Heard {
    private func heard(_ tab: Tabs) async throws -> [Stage.Heard] {
        let session = try await Demo().session
        let whereabouts = Whereabouts()
        if tab != .chats { whereabouts.tap(tab) }
        return try await Stage(
            FirstScreen(session: session, tab: tab), of: session, .dark, whereabouts
        ).heard()
    }

    private func labels(_ heard: [Stage.Heard], _ role: String) -> [String] {
        heard.filter { $0.role == role }.map(\.label)
    }

    @Test func aRowIsOneButtonThatReadsWhole() async throws {
        let chats = try await heard(.chats)
        // Nothing else is heard: not a spark, not the dot, not the hint
        // twice.
        #expect(
            chats.map(\.label) == [
                "Chats", "Travis, Plans the work and writes the cards", "Projects",
                "shop, 2 cards left", "csv-export, asks you, 3 cards left, new messages",
                "order-search, Find an order by its customer", "4 quiet projects",
                "Add a picture", "Send", "Ask Travis, or another bot with @", "", "Chats", "Board",
                "Factory",
            ])
        #expect(labels(chats, "AXHeading") == ["Chats", "Projects"])
        #expect(labels(chats, "AXTextField") == ["Ask Travis, or another bot with @"])
        #expect(labels(chats, "AXButton").count == 10)

        let board = try await heard(.board)
        #expect(
            labels(board, "AXHeading")
                == ["Board", "Backlog 2", "Ready 1", "In progress 0", "Review 1", "Done 0"])
        #expect(labels(board, "AXButton").contains("#65 Audit session cookies, no bot yet"))
        #expect(labels(board, "AXButton").contains("#64 Rotate JWT signing keys, Travis"))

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
            #expect(tabs.map(\.label) == ["Chats", "Board", "Factory"])
            #expect(tabs.map(\.isSelected) == Tabs.allCases.map { $0 == tab })
            #expect(tabs.allSatisfy { $0.frame.size == CGSize(width: 64, height: 44) })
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
        for one in try await heard(.chats) where one.role == "AXButton" && one.frame.minX == 20 {
            let isMore = one.label == "4 quiet projects"
            #expect(one.frame.height == (isMore ? 44 : 70), "\(one.label)")
        }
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
