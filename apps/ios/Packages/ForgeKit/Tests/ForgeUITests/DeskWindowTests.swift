#if os(macOS)
import ForgeDemo
import Foundation
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// The Mac app's window whole, as sharp as a Mac draws it: its sidebar beside
/// each place of the made-up factory. `FORGE_SHOTS=<folder>` keeps them, and
/// `FORGE_PLACES` says which, as `-open` names them. With `FORGE_OVER` they're
/// drawn as if the pointer were over everything.
@MainActor
@Suite(.serialized, .timeLimit(.minutes(5))) struct DeskWindow {
    private nonisolated static let window = Setting(
        name: "desk", screen: CGSize(width: 1_440, height: 900), foot: 0, head: 0)
    private nonisolated static let said = ProcessInfo.processInfo.environment
    private nonisolated static let places =
        said["FORGE_PLACES"]?.split(separator: " ").map(String.init)
        ?? [
            "chat", "project:shop", "done:shop", "bot:backend-developer", "card:83", "card:80",
        ]

    @Test(.enabled(if: said["FORGE_SHOTS"] != nil), arguments: places, [ColorScheme.dark, .light])
    func aPlaceIsDrawn(_ place: String, _ scheme: ColorScheme) async throws {
        let stage = try await stage(place) { $0.scheme = scheme }
        let name = place.map { $0.isLetter || $0.isNumber ? String($0) : "-" }.joined()
        // Build the accessibility tree too, as the navigation tests do.
        _ = try await stage.heard()
        _ = try stage.picture()
        try stage.picture().keep("w-\(name)-\(scheme)\(Self.isOver ? "-over" : "")")
        if place == "settings" {
            try await stage.scroll(widerThan: Desk.sidebar.most)
            try stage.picture().keep("w-settings-groups-\(scheme)")
        }
        if place == "project:shop" {
            let comparison = try await self.stage(place) {
                $0.scheme = scheme
                $0.screen = CGSize(width: 1_180, height: 780)
            }
            try comparison.picture().keep("w-project-comparison-\(scheme)")
            let narrow = try await self.stage(place) {
                $0.scheme = scheme
                $0.screen = Desk.leastWindow
            }
            try narrow.picture().keep("w-project-narrow-\(scheme)")
        }
    }

    private nonisolated static let isOver = said["FORGE_OVER"] != nil

    @Test func chatThenProjectsThenTheWholeTeamInMatchingRows() async throws {
        let heard = try await stage("chat") { _ in }.heard()
        let rows = heard.filter { $0.role == "AXButton" && $0.frame.maxX <= Desk.sidebar.most }
        let chat = try #require(rows.first { $0.label.hasPrefix("Chat, lead, 5") })
        #expect(chat.isSelected)
        let shop = try #require(rows.first { $0.label == "shop" })
        let bots = try #require(rows.first { $0.label == "Bots" })
        let lead = try #require(rows.first { $0.label == "lead, needs you" })
        #expect(chat.frame.maxY < shop.frame.minY && shop.frame.maxY < bots.frame.minY)
        #expect(bots.frame.maxY < lead.frame.minY)
        for name in ["lead", "backend-developer", "mobile", "tester", "code-reviewer", "designer"] {
            let matching = rows.filter { $0.label == name || $0.label.hasPrefix(name + ",") }
            try #require(matching.count == 1, "\(name)")
            #expect(matching[0].frame.size == chat.frame.size)
        }
        #expect(shop.frame.size == chat.frame.size)
        for place in ["Results", "Waiting for you", "Activity", "Knowledge", "Used", "Settings"] {
            #expect(!heard.contains { $0.role == "AXButton" && $0.label == place }, "\(place)")
        }
    }

    private func stage(_ place: String, _ change: (inout Setting) -> Void) async throws -> Stage {
        let session = Session(
            link: RevisedDeskLink(),
            clock: .demo())
        let stage = try await Stage(
            DeskView(session: session, opening: place).environment(\.isAllPointedAt, Self.isOver),
            of: session, Self.window.with(change))
        try await until { session.shown?.bots.value != nil && session.shown?.asks.value != nil }
        // What's pushed comes half a second after its first place.
        try await Task.sleep(for: .milliseconds(700))
        try await stage.settle()
        return stage
    }
}
#endif
