#if os(macOS)
import ForgeDemo
import ForgeWire
import Foundation
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct WorkStopTests {
    private func runs(_ bots: [String]) -> String {
        "[" + bots.enumerated().map { at, bot in
            "{\"number\":\(at + 1),\"id\":\"run-\(at + 1)\",\"bot\":\"\(bot)\",\"channel\":\"#83\",\"card\":83,\"status\":\"running\",\"standing\":\"working\",\"created_at_ms\":1,\"updated_at_ms\":1}"
        }.joined(separator: ",") + "]"
    }

    private func stage(_ bots: [String], width: Int = 760, scheme: ColorScheme = .dark) async throws
        -> (Stage, Session, QuestionLink)
    {
        let link = QuestionLink("[]")
        link.showRuns(runs(bots))
        let session = Session(link: link, clock: .demo(), grace: .zero)
        let setting = Setting(name: "stop", scheme: scheme,
            screen: CGSize(width: width, height: 780), foot: 0, head: 0)
        let stage = try await Stage(DeskView(session: session, opening: "card:83"), of: session, setting)
        try await until { session.shown?[card: 83].value != nil }
        try await Task.sleep(for: .milliseconds(700))
        try await stage.settle()
        return (stage, session, link)
    }

    private func open(_ stage: Stage) async throws {
        try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label == "Stop" }).press()
        try await until { stage.dialog != nil }
    }

    @Test(arguments: [["qa"], ["qa", "developer"]])
    func nothingStopsUntilTheNamedScopeIsConfirmed(_ bots: [String]) async throws {
        let (stage, _, link) = try await stage(bots)
        #expect(link.cancellations.isEmpty)
        try await open(stage)
        let parts = try stage.dialogParts()
        #expect(parts.words.contains { $0.contains("Semicolons, not commas") })
        for bot in bots { #expect(parts.words.contains { $0.contains(bot) }) }
        #expect(parts.words.contains { $0.contains("Bots they asked for help stop too.") })
        #expect(stage.dialog?.defaultButtonCell?.title == "Keep working")
        #expect(link.cancellations.isEmpty)
        try #require(parts.buttons.first { $0.title == "Stop" }).performClick(nil)
        try await until { link.cancellations.count == bots.count }
        #expect(link.cancellations == Array(1...bots.count))
    }

    @Test(arguments: [36, 53]) func returnOrEscapeKeepsWorking(_ key: Int) async throws {
        let (stage, _, link) = try await stage(["qa", "developer"])
        try await open(stage)
        try await until { try stage.dialogParts().buttons.contains { $0.keyEquivalent == "\r" } }
        try stage.press(UInt16(key), [], key == 36 ? "\r" : "\u{1B}", inDialog: true)
        try await until { stage.dialog == nil }
        #expect(link.cancellations.isEmpty)
    }

    @Test func aChangedListReplacesTheDialogAndRefusesItsOldStop() async throws {
        let (stage, session, link) = try await stage(["qa"])
        try await open(stage)
        let old = try #require(try stage.dialogParts().buttons.first { $0.title == "Stop" })
        link.showRuns(runs(["qa", "developer"]))
        let store = try #require(session.shown)
        store.retry([.runs])
        await store.settled()
        try await until { try stage.dialog != nil && stage.dialogParts().words.contains { $0.contains("developer") } }
        old.performClick(nil)
        #expect(link.cancellations.isEmpty)
        try #require(try stage.dialogParts().buttons.first { $0.title == "Stop" }).performClick(nil)
        try await until { link.cancellations == [1, 2] }
    }

    @Test func disconnectedConfirmationSendsNothing() async throws {
        let (stage, session, link) = try await stage(["qa"])
        try await open(stage)
        try #require(session.shown).isConnected = false
        try #require(try stage.dialogParts().buttons.first { $0.title == "Stop" }).performClick(nil)
        #expect(link.cancellations.isEmpty)
    }

    @Test(.enabled(if: ProcessInfo.processInfo.environment["FORGE_SHOTS"] != nil),
          arguments: [760, 1_180], [ColorScheme.dark, .light])
    func namedStopPictures(_ width: Int, _ scheme: ColorScheme) async throws {
        let (stage, _, _) = try await stage(["qa", "developer"], width: width, scheme: scheme)
        try stage.picture().keep("stop-\(width)-\(scheme)-work")
        try await open(stage)
        try stage.dialogPicture().keep("stop-\(width)-\(scheme)-confirmation")
        try #require(try stage.dialogParts().buttons.first { $0.title == "Keep working" }).performClick(nil)
    }
}
#endif
