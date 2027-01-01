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
         "taint_sources": ["a web page"], "routine": null, "asked": null, "said": "The payment was not retried."}, "steps": []}
        """
    nonisolated static let why = "the payment sandbox answered 503"
    nonisolated static let outside = "It has read content from outside: a web page."

    @Test(arguments: [Setting.dark, .light])
    func failedWorkAndItsOutsideRunKeepTheirOwnMarks(_ setting: Setting) async throws {
        let detail = try #require(JSONSerialization.jsonObject(with: Data(Self.answer.utf8)) as? [String: Any])
        let runObject = try #require(detail["run"])
        let run = String(decoding: try JSONSerialization.data(withJSONObject: runObject), as: UTF8.self)
        let card = """
            {"card": {"number": 84, "column": "in_progress", "title": "Retry a failed payment",
             "project": "shop", "priority": "normal", "assignee": {"bot": "developer"},
             "run": {"number": 145, "bot": "developer", "status": "failed"},
             "description": "Keep the payment safe.", "created_at_ms": 1798100000000,
             "updated_at_ms": 1798106280000}, "tainted": false, "description_by": "you"}
            """
        let link = StagedLink(answers: [.runList: "[\(run)]", .cardShow: card, .channelHistory: "[]"], isWriting: false)
        let demo = try await Demo(link: link)
        let whereabouts = Whereabouts()
        whereabouts.tap(.bots)
        let stage = try await Stage(FirstScreen(session: demo.session, tab: .bots),
                                    of: demo.session, setting, whereabouts)
        let heard = try await stage.heard()
        let failed = try #require(heard.first { $0.label.contains("got stuck on: Retry a failed payment") }, "\(heard.map(\.label))")
        let drawn = try stage.picture()
        #expect(drawn.has(.failed, in: failed.frame, setting.scheme))
        #expect(!drawn.has(.bad, in: failed.frame, setting.scheme))
        failed.press()
        #expect(whereabouts.open[.bots] == [.card(84)])
        let work = try await Stage(PushedScreen(session: demo.session, place: .card(84), tab: .bots),
                                   of: demo.session, setting, whereabouts, at: .card(84))
        let workHeard = try await work.heard()
        let failure = try #require(workHeard.first { $0.label == Self.why })
        let warning = try #require(workHeard.first { $0.label == Self.outside })
        #expect(warning.frame.maxY <= failure.frame.minY)
        let words = try #require(workHeard.first { $0.label == "The payment was not retried." })
        #expect(warning.frame.maxY <= words.frame.minY)
        #expect(!workHeard.contains { $0.label == Written.warnsOfTitle })
        let whyMarked = failure.frame.offsetBy(dx: -Space.lead - Space.m, dy: 0).union(failure.frame)
        #expect(try work.picture().has(.failed, in: whyMarked, setting.scheme))
        #expect(try !work.picture().has(.bad, in: whyMarked, setting.scheme))
        let marked = CGRect(x: Phone.pageInset, y: warning.frame.minY,
                            width: warning.frame.maxX - Phone.pageInset, height: warning.frame.height)
        #expect(try work.picture().has(.bad, in: marked, setting.scheme))
        try work.picture().keep("phone-failed-work-\(setting.name)")
    }

    /// `lead` is how far before the words their mark begins at most.
    static func check(
        _ stage: Stage, _ setting: Setting, _ device: String, lead: CGFloat = Space.xl
    ) async throws {
        // Heard first: that waits until the run is read and drawn.
        let heard = try await stage.heard()
        let drawn = try stage.picture()
        try drawn.keep("run-failed-\(device)-\(setting.name)")
        for (words, mark, other) in [(why, Paint.failed, Paint.bad), (outside, .bad, .failed)] {
            let line = try #require(heard.first { $0.label.contains(words) }).frame
            let start = line.offsetBy(dx: -lead, dy: 0).union(line)
            #expect(drawn.has(mark, in: start, setting.scheme), "\(words)")
            #expect(!drawn.has(other, in: start, setting.scheme), "\(words)")
        }
    }
}
