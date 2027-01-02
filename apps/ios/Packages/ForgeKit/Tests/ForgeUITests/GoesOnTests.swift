import Foundation
import ForgeWire
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// Work that needs a word but has no ask comes into Chat's question panel.
@MainActor @Suite(.serialized) struct GoesOn {
    private static let there = "Let this run go on from your Mac."

    @Test(arguments: [Setting.dark, .light])
    func theQuestionPanelSaysWhereWorkCanGoOn(_ setting: Setting) async throws {
        let (stage, link, _) = try await stage(standing: "can_go_on", setting)
        let heard = try await stage.heard()
        let head = try #require(heard.first { $0.label == "backend-developer can go on" }, "\(heard.map(\.label))")
        let says = try #require(heard.first { $0.label == Self.there })
        #expect(says.frame.minY > head.frame.maxY)
        #expect(heard.contains { $0.label.contains("Semicolons, not commas") })
        #expect(heard.contains { $0.role == "AXButton" && $0.label == "Open card #83" })
        let stop = try #require(heard.first { $0.label == "Stop backend-developer" })
        #expect(stop.isOn)
        #expect(!heard.contains { ["Go on", "Give it up…", "See what it did"].contains($0.label) })
        #expect(!link.calls.contains(.runCancel), "showing the question changes nothing")
        #expect(try link.posts.isEmpty)
        try stage.picture().keep("phone-can-go-on-\(setting.name)")
    }

    @Test func awayCannotStopOrResumeTheWork() async throws {
        let (stage, link, demo) = try await stage(standing: "can_go_on")
        link.lose(.macAway)
        try await until { !demo.store.isConnected }
        let heard = try await stage.heard()
        let stop = try #require(heard.first { $0.label == "Stop backend-developer" })
        #expect(!stop.isOn)
        stop.press()
        #expect(!link.calls.contains(.runCancel))
        #expect(!heard.contains { $0.label == "Go on" })
        #expect(heard.contains { $0.label == Self.there })
    }

    @Test(arguments: ["working", "waits_for_claude"])
    func workThatNeedsNoWordDoesNotBecomeAQuestion(_ standing: String) async throws {
        let (stage, _, _) = try await stage(standing: standing)
        let heard = try await stage.heard()
        #expect(!heard.contains { $0.label == Self.there || $0.label == "Later" })
        #expect(heard.contains { $0.role == "AXTextField" })
    }

    private func stage(
        standing: String, _ setting: Setting = .dark
    ) async throws -> (Stage, StagedLink, Demo) {
        let run = """
            {"number": 151, "id": "01JFW6ZK3T0000000000000151", "bot": "backend-developer", "channel": "#83",
             "status": "waiting", "wait_reason": "subscription", "standing": "\(standing)",
             "authorization": "you_confirmed", "mode": "autonomous", "created_at_ms": 1798108740000,
             "updated_at_ms": 1798108860000, "error": null, "tokens_in": 52000, "tokens_out": 4000,
             "project": "shop", "card": 83, "card_title": "Semicolons, not commas", "tainted": false,
             "taint_sources": [], "routine": null, "asked": null, "said": null}
            """
        let link = StagedLink(answers: [.approvalList: "[]", .runList: "[\(run)]"], isWriting: false)
        let demo = try await Demo(link: link)
        let whereabouts = Whereabouts()
        let stage = try await Stage(
            FirstScreen(session: demo.session, tab: .chats), of: demo.session, setting, whereabouts)
        return (stage, link, demo)
    }
}
