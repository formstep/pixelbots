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
            "chat", "results", "bots", "knowledge", "used", "settings", "project:shop",
            "files:shop", "bot:developer", "memory:developer", "about:developer", "card:83", "card:80",
        ]

    @Test(.enabled(if: said["FORGE_SHOTS"] != nil), arguments: places, [ColorScheme.dark, .light])
    func aPlaceIsDrawn(_ place: String, _ scheme: ColorScheme) async throws {
        let stage = try await stage(place) { $0.scheme = scheme }
        let name = place.map { $0.isLetter || $0.isNumber ? String($0) : "-" }.joined()
        // The first one lacks some of the sidebar beside large pictures.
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
        }
    }

    private nonisolated static let isOver = said["FORGE_OVER"] != nil

    @Test func theSidebarHasOnlyChatResultsProjectsAndBots() async throws {
        let heard = try await stage("chat") { _ in }.heard()
        for place in ["Chat", "Results", "shop", "Bots", "developer", "New project", "New bot"] {
            #expect(heard.contains { $0.role == "AXButton" && $0.label.hasPrefix(place) }, "\(place)")
        }
        for place in ["Waiting for you", "Activity", "Knowledge", "Used", "Settings"] {
            #expect(!heard.contains { $0.role == "AXButton" && $0.label == place }, "\(place)")
        }
        #expect(!heard.contains { $0.role == "AXButton" && $0.label.hasPrefix("lead") })
        // Native menu buttons keep their label to themselves in this AX tree.
        #expect(heard.contains { $0.role == "AXMenuButton" && $0.frame.maxX <= Desk.sidebar.most })
    }

    private func stage(_ place: String, _ change: (inout Setting) -> Void) async throws -> Stage {
        let session = Session(
            link: ["results", "card:80"].contains(place) ? FinishedDeskLink() : DemoLink(hasPast: true),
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
