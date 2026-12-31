import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// What a phone without a key sends, drawn: a mention's answer, and a message
/// that isn't the Mac's yet (docs/spec-ios.md §6.8, §10.2).
@MainActor
@Suite(.serialized, .timeLimit(.minutes(5))) struct SendingDrawn {
    private static let asks = """
        [{"id": 1, "status": "pending", "run": null, "requested_by": "qa", "answer": null,
          "channel": "shop", "created_at_ms": 1798109000001,
          "ask": {"kind": "mention", "bot": "qa", "channel": "shop", "run": 1,
                  "text": "@you The refund test needs a real order number."}},
         {"id": 2, "status": "pending", "run": null, "requested_by": "designer", "answer": null,
          "channel": "#40", "created_at_ms": 1798109000002,
          "ask": {"kind": "question", "about": "a", "question": "Which?", "choices": ["Red"]}}]
        """

    private func world(held: Set<ForgeWire.Method> = []) async throws -> (StagedLink, Demo) {
        let link = StagedLink(
            answers: [.approvalList: Self.asks, .approvalResolve: "{}"], held: held,
            isWriting: false, writesOnce: true, answerMeans: .unsigned)
        return (link, try await Demo(link: link))
    }

    /// The ask's page: it's answered nowhere else.
    private func page(_ id: Int, _ demo: Demo) async throws -> Stage {
        try await Stage(
            PushedScreen(session: demo.session, place: .ask(id), tab: .waiting), of: demo.session,
            at: .ask(id))
    }

    private func find(_ label: String, on stage: Stage) async throws -> Stage.Heard {
        try #require(try await stage.heard().first { $0.label == label }, "\(label)")
    }

    // MARK: A mention

    @Test func aMentionAndAQuestionAreAnsweredWithoutAKey() async throws {
        let (link, demo) = try await world(held: [.approvalResolve])
        let stage = try await page(1, demo)
        for answer in ["Seen", "Dismiss it"] { #expect(try await find(answer, on: stage).isOn) }
        #expect(try await find("Red", on: page(2, demo)).isOn)
        try stage.picture().keep("mention-dark")

        try await find("Seen", on: stage).press()
        try await until { link.calls.contains(.approvalResolve) }
        // The mark that turns never rests, so nothing waits for it to.
        #expect(demo.store.answers.standing(of: 1, in: demo.store).going == .once)
        link.answer(.approvalList, "[]")
        link.release(.approvalResolve)
        try await until { demo.store.asks.value == [] }
        #expect(link.calls.count { $0 == .approvalResolve } == 1)
    }

    @Test func howAMentionsAnswerStandsIsDrawn() async throws {
        let (_, demo) = try await world()
        let ask = try #require(demo.store.asks.value?.first)
        var going = PhoneAnswers.Standing()
        going.going = .once
        var failed = PhoneAnswers.Standing()
        failed.problem = PhoneAnswers.lost
        for (name, standing, isAway) in [
            ("going", going, false), ("failed", failed, false), ("away", failed, true),
        ] {
            for setting in [Setting.dark, .light] {
                var giving = Giving()
                (giving.way, giving.standing) = (.noKey, standing)
                let page = AskPage(
                    ask, demo.store.place(of: ask), demo.store.leader, demo.seen().moment)
                let stage = try await Stage(
                    AskView(
                        page: page, look: nil, talk: nil, isOn: !isAway, isAway: isAway,
                        giving: giving
                    ).padding(Space.margin),
                    of: demo.session, setting)
                let heard = try await stage.heard()
                try stage.picture().keep("mention-\(name)-\(setting.name)")
                let seen = try #require(heard.first { $0.label == "Seen" })
                #expect(seen.isOn == (name == "failed"), "\(name)")
                #expect((seen.value == "Sending") == (name == "going"), "\(name)")
                // Never two lines.
                #expect(
                    heard.contains { $0.label.contains(PhoneAnswers.lost) } == (name == "failed"))
                #expect(heard.contains { $0.label == "Connect to answer." } == isAway)
            }
        }
    }

    // MARK: A message

    @Test func aMessageOffersOnlyWhatCanStillBeDone() async throws {
        let session = try await Demo().session
        let words = "Can you round the amounts to two places in the export too?"
        for (name, state, isTooOld, isConnected, says, offers) in [
            ("held", .held, false, false, "Not sent yet", []),
            ("unconfirmed", .unconfirmed, false, true, "Not confirmed", ["Send again", "Delete"]),
            ("too-old", .unconfirmed, true, true, OutgoingView.tooOld, ["Delete"]),
            (
                "not-kept", .refused(ChatStore.notKept), false, true, ChatStore.notKept,
                ["Send again", "Delete"]
            ),
            ("refused-too-old", .refused("not now"), true, true, "not now", ["Delete"]),
        ] as [(String, Outgoing.State, Bool, Bool, String, [String])] {
            for setting in [Setting.dark, .light] {
                let message = Outgoing(id: UUID(), text: words, state: state)
                let view = OutgoingView(
                    message: message, reading: Reading(words), bots: [], isConnected: isConnected,
                    isTooOld: isTooOld, showAll: {}, send: {}, delete: {})
                let stage = try await Stage(
                    view.frame(maxWidth: .infinity, alignment: .trailing).padding(Space.margin),
                    of: session, setting)
                let heard = try await stage.heard()
                try stage.picture().keep("message-\(name)-\(setting.name)")
                #expect(heard.contains { $0.label.contains(says) }, "\(name)")
                let buttons = heard.filter { $0.role == "AXButton" }
                #expect(buttons.map(\.label) == offers, "\(name)")
                #expect(Set(buttons.map(\.frame.minY)).count <= 1, "side by side")
            }
        }
    }
}
