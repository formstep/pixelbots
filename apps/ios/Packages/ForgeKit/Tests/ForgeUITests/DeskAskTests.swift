import SwiftUI
import Testing

@testable import ForgeText
@testable import ForgeUI

/// The Mac app shows an ask whole and can't answer one yet: nothing there may
/// look as if it did.
@MainActor
@Suite(.serialized) struct DeskAsks {
    private nonisolated static let answers: [AskPage.Answers] = [
        .signed("Allow once", "Deny"), .choices(["Red", "Blue"]), .choices([]),
        .notYet(card: 85), .mention(in: "shop"),
    ]

    private func heard(_ answers: AskPage.Answers, isDesk: Bool) async throws -> [Stage.Heard] {
        let page = AskPage(
            bot: "qa", head: "qa wants to run a command", box: [.command("cargo test")],
            answers: answers)
        return try await Stage(
            AskView(page: page, look: nil, talk: nil, isOn: true, canSend: true)
                .environment(\.isDesk, isDesk),
            of: try await Demo().session
        ).heard()
    }

    @Test(arguments: answers) func noAnswerCanBeGivenOnTheMac(_ answers: AskPage.Answers) async throws {
        let heard = try await heard(answers, isDesk: true)
        #expect(!heard.contains { $0.role == "AXButton" || $0.role == "AXTextField" })
        #expect(heard.contains { $0.label.contains("cargo test") }, "the command stays whole")
        #expect(heard.contains { $0.label.hasPrefix("Answer it in the terminal") })
        if case .choices(let choices) = answers {
            for choice in choices { #expect(heard.contains { $0.label.hasSuffix(choice) }) }
        }
    }

    /// The phone's are as they were.
    @Test(arguments: answers) func thePhoneDrawsThem(_ answers: AskPage.Answers) async throws {
        #expect(try await heard(answers, isDesk: false).contains { $0.role == "AXButton" })
    }
}
