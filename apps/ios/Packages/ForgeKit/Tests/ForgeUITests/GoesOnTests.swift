import Foundation
import ForgeWire
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// A run that can go on is let go on from the Mac, and the amber tray says
/// you're needed. So the phone says where (docs/design/ios/card-can-go-on.html).
@MainActor
@Suite(.serialized) struct GoesOn {
    private static let there = "Let this run go on from your Mac."

    @Test(arguments: [Setting.dark, .light])
    func aCardSaysWhereItsRunGoesOn(_ setting: Setting) async throws {
        let stage = try await stage(.card(83), standing: "can_go_on", setting)
        let heard = try await stage.heard()
        let state = try #require(heard.first { $0.label.hasPrefix("can go on, ") })
        let says = try #require(heard.first { $0.label == Self.there })
        #expect(says.frame.minY >= state.frame.maxY - Space.s && says.frame.minX == Space.margin)
        let stop = try #require(heard.first { $0.label == "Stop backend-developer" })
        #expect(stop.isOn && stop.frame.maxY <= says.frame.midY, "it can still be stopped")
        #expect(!heard.contains { $0.label.hasSuffix("run go on") }, "no button that does nothing")
        try stage.picture().keep("card-can-go-on-\(setting.name)")
    }

    @Test func itsPageSaysItBeforeTheFacts() async throws {
        let stage = try await stage(.run(151), standing: "can_go_on")
        let turns = try await stage.heardInTurn().map(\.label)
        let says = try #require(turns.firstIndex(of: Self.there))
        let used = try #require(turns.firstIndex { $0.hasPrefix("used, ") })
        #expect(says < used, "\(turns)")
        try stage.picture().keep("run-can-go-on")
    }

    @Test(arguments: ["working", "waits_for_claude"])
    func aRunThatNeedsNoWordSaysNothing(_ standing: String) async throws {
        for place in [Place.card(83), .run(151)] {
            let heard = try await stage(place, standing: standing).heard()
            #expect(!heard.contains { $0.label == Self.there }, "\(place)")
        }
    }

    private func stage(
        _ place: Place, standing: String, _ setting: Setting = .dark
    ) async throws -> Stage {
        let run = """
            {"number": 151, "id": "01JFW6ZK3T0000000000000151", "bot": "backend-developer", "channel": "#83",
             "status": "waiting", "wait_reason": "subscription", "standing": "\(standing)",
             "authorization": "you_confirmed", "mode": "autonomous", "created_at_ms": 1798108740000,
             "updated_at_ms": 1798108860000, "error": null, "tokens_in": 52000, "tokens_out": 4000,
             "project": "shop", "card": 83, "card_title": "Semicolons, not commas", "tainted": false,
             "taint_sources": [], "routine": null, "asked": null, "said": null}
            """
        let link = StagedLink(
            answers: [.runList: "[\(run)]", .runGet: #"{"run": \#(run), "steps": []}"#],
            isWriting: false)
        let demo = try await Demo(link: link)
        let whereabouts = Whereabouts()
        whereabouts.tap(.chats)
        return try await Stage(
            PushedScreen(session: demo.session, place: place, tab: .chats),
            of: demo.session, setting, whereabouts, at: place)
    }
}
