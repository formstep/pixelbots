import Foundation
import ForgeWire
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// The failure keeps its own mark regardless of what the pixelbot read.
@MainActor
@Suite(.serialized) struct FailedRun {
    nonisolated static let answer = """
        {"run": {"number": 145, "id": "01JFW6ZK3T0000000000000145", "bot": "backend-developer", "channel": "#84",
         "status": "failed", "wait_reason": null, "standing": "failed", "authorization": "you_confirmed",
         "mode": "autonomous", "created_at_ms": 1798105800000, "updated_at_ms": 1798106280000,
         "error": "\(why)", "tokens_in": 52000, "tokens_out": 4000,
         "project": "shop", "card": 84, "card_title": "Retry a failed payment", "tainted": true,
         "taint_sources": ["a web page"], "routine": null, "asked": null, "said": "The payment was not retried."}, "steps": []}
        """
    nonisolated static let why = "the payment sandbox answered 503"
    nonisolated static let outside = "It has read content from outside: a web page."

    @Test(arguments: [Setting.dark, .light], [false, true])
    func failedWorkKeepsItsReasonWithoutAnOutsideNotice(_ setting: Setting, _ failureOnly: Bool) async throws {
        let detail = try #require(JSONSerialization.jsonObject(with: Data(Self.answer.utf8)) as? [String: Any])
        var runObject = try #require(detail["run"] as? [String: Any])
        let reason = failureOnly
            ? "The payment sandbox answered 503 after waiting for a connection. No payment was taken. Please try again later."
            : Self.why
        if failureOnly {
            runObject["said"] = NSNull()
            runObject["error"] = reason
        }
        let run = String(decoding: try JSONSerialization.data(withJSONObject: runObject), as: UTF8.self)
        let card = """
            {"card": {"number": 84, "column": "in_progress", "title": "Retry a failed payment",
             "project": "shop", "priority": "normal", "assignee": {"bot": "backend-developer"},
             "run": {"number": 145, "bot": "backend-developer", "status": "failed"},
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
        let failure = try #require(workHeard.first { $0.label == reason })
        #expect(!workHeard.contains { $0.label.contains("content from outside") })
        let time = demo.seen().moment.when(1798106280000)
        let bylines = workHeard.filter { $0.label.contains("backend-developer") && $0.label.contains(time) }
        #expect(bylines.count == (failureOnly ? 1 : 2))
        let last = try #require(bylines.last)
        #expect(last.frame.maxY <= failure.frame.minY)
        #expect(!workHeard.contains { $0.label == time })
        let failedChip = try #require(workHeard.first { $0.label == "Status: failed" })
        #expect(failedChip.frame.maxY <= failure.frame.minY)
        let picture = try work.picture()
        #expect(picture.has(.bad, in: failedChip.frame, setting.scheme))
        let icon = try #require(workHeard.first { $0.label == "Failed" })
        #expect(icon.frame.minX == Phone.pageInset)
        #expect(abs(failure.frame.minX - icon.frame.maxX - Space.s) < 1)
        let assignee = try #require(workHeard.first { $0.label == "Assigned to: backend-developer" })
        let look = try #require(demo.store.looks["backend-developer"])
        #expect(picture.hasFace(look.hue, in: assignee.frame))
        for byline in bylines {
            #expect(byline.frame.minX == Phone.pageInset)
            #expect(picture.hasFace(look.hue, in: byline.frame))
        }
        #expect(picture.has(.failed, in: failedChip.frame, setting.scheme))
        let reply = workHeard.first { $0.label == "The payment was not retried." }
        if failureOnly {
            #expect(reply == nil)
            #expect(failure.frame.height > Space.tap)
            #expect(!workHeard.contains { $0.label == "got stuck" })
        } else {
            let words = try #require(reply)
            #expect(words.frame.minX == Phone.pageInset)
            let first = try #require(bylines.first)
            #expect(first.frame.maxY <= words.frame.minY)
            #expect(words.frame.maxY < last.frame.minY)
        }
        let whyMarked = failure.frame.offsetBy(dx: -Space.lead - Space.m, dy: 0).union(failure.frame)
        #expect(picture.has(.failed, in: whyMarked, setting.scheme))
        #expect(!picture.has(.bad, in: whyMarked, setting.scheme))
        try picture.keep("phone-failed-work-\(failureOnly ? "only-" : "")\(setting.name)")

        let place = Place.originalCard(84)
        whereabouts.push(place)
        let original = try await Stage(PushedScreen(session: demo.session, place: place, tab: .bots),
                                       of: demo.session, setting, whereabouts, at: place)
        let labels = try await original.heard().map(\.label)
        #expect(labels.contains("Status: failed"))
        #expect(labels.contains("Column: In progress"), "\(labels)")
    }

    /// `lead` is how far before the words their mark begins at most.
    static func check(
        _ stage: Stage, _ setting: Setting, _ device: String, lead: CGFloat = Space.xl
    ) async throws {
        // Heard first: that waits until the run is read and drawn.
        let heard = try await stage.heard()
        let drawn = try stage.picture()
        try drawn.keep("run-failed-\(device)-\(setting.name)")
        #expect(!heard.contains { $0.label.contains(outside) })
        let line = try #require(heard.first { $0.label.contains(why) }).frame
        let start = line.offsetBy(dx: -lead, dy: 0).union(line)
        #expect(drawn.has(.failed, in: start, setting.scheme))
        #expect(!drawn.has(.bad, in: start, setting.scheme))
    }
}
