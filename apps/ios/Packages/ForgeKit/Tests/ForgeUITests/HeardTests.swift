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
        if tab != .bots { whereabouts.tap(tab) }
        return try await Stage(
            FirstScreen(session: session, tab: tab), of: session, .dark, whereabouts
        ).heard()
    }

    private func labels(_ heard: [Stage.Heard], _ role: String) -> [String] {
        heard.filter { $0.role == role }.map(\.label)
    }

    @Test func aRowIsOneButtonThatReadsWhole() async throws {
        let bots = try await heard(.bots)
        // Nothing else is heard: not a spark, not the dot, not the hint
        // twice.
        #expect(
            bots.map(\.label) == [
                "Bots", "lead, Plans the work and writes the cards",
                "developer, asks you, to run a command",
                "designer, asks you, which mock to build for #62",
                "reviewer, Reads every change before it lands", "qa, Tests what the others built",
                "ops, working, 2 min, new messages", "Channels", "all, every bot",
                "csv-export, lead, developer, designer, new messages", "Add a picture", "Send",
                "Ask lead, or another bot with @", "", "Bots", "Board", "Factory",
            ])
        #expect(labels(bots, "AXHeading") == ["Bots", "Channels"])
        #expect(labels(bots, "AXTextField") == ["Ask lead, or another bot with @"])
        #expect(labels(bots, "AXButton").count == 13)

        let board = try await heard(.board)
        #expect(
            labels(board, "AXHeading")
                == ["Board", "Backlog 2", "Ready 1", "In progress 2", "Review 0", "Done 1"])
        #expect(labels(board, "AXButton").contains("#65 Audit session cookies, no bot yet"))
        #expect(
            labels(board, "AXButton").contains("#62 Export button, designer, asks you"))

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
            #expect(tabs.map(\.label) == ["Bots", "Board", "Factory"])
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
        for one in try await heard(.bots) where one.role == "AXButton" && one.frame.minX == 20 {
            let isChannel = one.label.hasPrefix("all") || one.label.hasPrefix("csv-export")
            #expect(one.frame.height == (isChannel ? 46 : 70), "\(one.label)")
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
        for lead in [Lead.channel, .none, .symbol(.failed, .bad), .symbol(.noBot, .muted)] {
            #expect(measure(lead) == 46, "\(lead)")
        }
    }
}
