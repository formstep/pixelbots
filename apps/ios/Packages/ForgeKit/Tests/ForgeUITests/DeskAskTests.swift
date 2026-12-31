import AskSamples
import ForgeDemo
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// An ask in the Mac app: whole, and with every answer it takes and no other.
@MainActor
@Suite(.serialized) struct DeskAsks {
    private func stage(_ info: ApprovalInfo, isAway: Bool = false) async throws -> (Stage, Demo) {
        let demo = try await Demo()
        let stage = try await Stage(
            DeskAsk(info: info, store: demo.store, seen: demo.seen(isAway: isAway))
                .environment(\.isDesk, true),
            of: demo.session)
        // No answer is taken in its first moment.
        try await Task.sleep(for: Desk.rest * 2)
        return (stage, demo)
    }

    private func buttons(_ stage: Stage) async throws -> [String] {
        try await stage.heard().filter { $0.role == "AXButton" }.map(\.label)
    }

    @Test(arguments: Asks.all.keys.sorted())
    func itOffersWhatTheAskTakes(kind: String) async throws {
        let info = try Asks.info(try #require(Asks.all[kind]?.first))
        let takes = Answering(info)
        let labels = try await buttons(try await stage(info).0)
        for answer in [takes.yes, takes.no].compactMap(\.self) + takes.choices {
            #expect(labels.contains { $0.hasSuffix(answer) }, "\(kind): \(answer) in \(labels)")
        }
        #expect(labels.contains("Allow more") == (takes.keeps != nil), "\(kind)")
        #expect(!labels.contains { $0.contains("Face ID") })
    }

    /// What this version can't show whole takes nothing here.
    @Test func anAskThatHoldsMoreHasNoButton() async throws {
        let ask = try #require(try Asks.withOneMore("command").last)
        let (stage, _) = try await stage(Asks.info(ask))
        let labels = try await buttons(stage)
        for answer in ["Allow once", "Deny", "Allow more", "Edit"] { #expect(!labels.contains(answer)) }
        #expect(try await stage.heard().contains { $0.label.contains("forge approval show 3") })
    }

    @Test func aClickAnswersIt() async throws {
        let demo = try await Demo()
        let info = try #require(demo.store.waitingAsks.first { $0.id == 41 })
        let stage = try await Stage(
            DeskAsk(info: info, store: demo.store, seen: demo.seen()).environment(\.isDesk, true),
            of: demo.session)
        try await Task.sleep(for: Desk.rest * 2)
        #expect(try await stage.heard().contains { $0.label.contains("cargo test --workspace --locked") })
        try #require(try await stage.heard().first { $0.label == "Allow once" }).press()
        try await until { !demo.store.waitingAsks.contains { $0.id == 41 } }
    }
}

/// The phone's are as they were.
@MainActor
@Suite(.serialized) struct PhoneAsks {
    private nonisolated static let answers: [AskPage.Answers] = [
        .signed("Allow once", "Deny"), .choices(["Red", "Blue"]), .choices([]),
        .notYet(card: 85), .mention(in: "shop"),
    ]

    @Test(arguments: answers) func thePhoneDrawsThem(_ answers: AskPage.Answers) async throws {
        let page = AskPage(
            bot: "qa", head: "qa wants to run a command", box: [.command("cargo test")],
            answers: answers)
        let heard = try await Stage(
            AskView(page: page, look: nil, talk: nil, isOn: true, canSend: true),
            of: try await Demo().session
        ).heard()
        #expect(heard.contains { $0.role == "AXButton" })
    }
}
