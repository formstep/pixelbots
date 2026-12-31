import Foundation
import ForgeWire
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// Why a run failed has the mark of what failed, and that it had read content
/// from outside the one of a warning (DESIGN.md, "Icons").
@MainActor
@Suite(.serialized) struct FailedRun {
    nonisolated static let answer = """
        {"run": {"number": 145, "id": "01JFW6ZK3T0000000000000145", "bot": "developer", "channel": "#84",
         "status": "failed", "wait_reason": null, "standing": "failed", "authorization": "you_confirmed",
         "mode": "autonomous", "created_at_ms": 1798105800000, "updated_at_ms": 1798106280000,
         "error": "\(why)", "tokens_in": 52000, "tokens_out": 4000,
         "project": "shop", "card": 84, "card_title": "Retry a failed payment", "tainted": true,
         "taint_sources": ["a web page"], "routine": null, "asked": null, "said": null}, "steps": []}
        """
    nonisolated static let why = "the payment sandbox answered 503"
    nonisolated static let outside = "It has read content from outside: a web page."

    @Test(arguments: [Setting.dark, .light])
    func whyItFailedAndWhatItReadHaveTheirOwnMarks(_ setting: Setting) async throws {
        let link = StagedLink(answers: [.runGet: Self.answer], isWriting: false)
        let demo = try await Demo(link: link)
        let whereabouts = Whereabouts()
        whereabouts.tap(.projects)
        let stage = try await Stage(
            PushedScreen(session: demo.session, place: .run(145), tab: .projects),
            of: demo.session, setting, whereabouts, at: .run(145))
        try await Self.check(stage, setting, "phone")
    }

    static func check(_ stage: Stage, _ setting: Setting, _ device: String) async throws {
        let drawn = try stage.picture()
        try drawn.keep("run-failed-\(device)-\(setting.name)")
        let heard = try await stage.heard()
        for (words, mark, other) in [(why, Paint.failed, Paint.bad), (outside, .bad, .failed)] {
            let line = try #require(heard.first { $0.label.contains(words) }).frame
            let start = line.offsetBy(dx: -Space.xl, dy: 0).union(line)
            #expect(drawn.has(mark, in: start, setting.scheme), "\(words)")
            #expect(!drawn.has(other, in: start, setting.scheme), "\(words)")
        }
    }
}
