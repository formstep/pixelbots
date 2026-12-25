import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// The tabs drawn on a Mac at a phone's size. They aren't compared with a
/// kept picture: a Mac sets type otherwise than a phone, and the system's
/// bar isn't in them (docs/spec-ios.md §12.1). What's checked is that a
/// screen has its colors and its measures; `FORGE_SHOTS=<folder>` keeps the
/// pictures for looking.
@MainActor
@Suite(.serialized) struct Pictures {
    @Test(arguments: Tabs.allCases)
    func eachTabIsDrawnInItsColors(tab: Tabs) async throws {
        let session = try await Demo().session
        let paints: [Paint] =
            switch tab {
            case .bots: [.good, .botSky, .botLime, .botViolet, .botOrchid, .botTeal, .botRose]
            case .board: [.botSky, .botLime, .botViolet]
            case .factory: [.bad, .good, .botLime, .botViolet, .botRose]
            }
        for look in Setting.all {
            let screen = FirstScreen(session: session, tab: tab)
            let drawn = try await draw(screen, of: session, look, Whereabouts())
            try keep(drawn, "\(tab.rawValue.lowercased())-\(look.name)")
            // The largest text leaves room for the first rows only.
            let all = look.size == .large ? paints : []
            let missing = ([.canvas, .text, .muted, .accentFill] + all)
                .filter { !drawn.has($0, look.scheme) }
            #expect(missing == [], "\(tab), \(look.name)")
        }
    }
}
