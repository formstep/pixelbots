#if os(macOS)
import AppKit
import ForgeDemo
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// Deleting the open project in the Mac app's window: ⌘⌫, the system's own
/// dialog, and where the window goes after.
@MainActor
@Suite(.serialized, .timeLimit(.minutes(2))) struct DeskDeletingTests {
    private static let window = Setting(name: "desk", screen: CGSize(width: 1_180, height: 780), foot: 0, head: 0)
    private static let backspace: UInt16 = 51
    private nonisolated static let enter: UInt16 = 36
    private nonisolated static let escape: UInt16 = 53

    private func open(_ place: String, _ scheme: ColorScheme = .dark) async throws -> (Stage, FactoryStore) {
        let session = Session(link: DemoLink(hasPast: true), clock: .demo(), grace: .zero)
        let stage = try await Stage(
            DeskView(session: session, opening: place), of: session, Self.window.with { $0.scheme = scheme })
        try await until { session.shown?.projects.value != nil && session.shown?.bots.value != nil }
        // What's pushed comes half a second after its first place.
        try await Task.sleep(for: .milliseconds(700))
        try await stage.settle()
        return (stage, try #require(session.shown))
    }

    private func isChosen(_ label: String, _ stage: Stage) async throws -> Bool {
        try await stage.heard().contains { $0.role == "AXButton" && $0.label.contains(label) && $0.isSelected }
    }

    @Test(arguments: ["project:csv import", "board:csv import", "files:csv import"])
    func theOpenProjectIsDeletedOnceYouSaidSo(_ place: String) async throws {
        let (stage, store) = try await open(place)
        try stage.press(Self.backspace, .command)
        try await until { stage.dialog != nil }
        let (buttons, words) = try stage.dialogParts()
        #expect(words.contains("Delete csv import?"), "\(words)")
        #expect(words.contains { $0.hasPrefix("This can't be undone. ") }, "\(words)")
        #expect(store.project("csv import") != nil)
        try #require(buttons.first { $0.title == "Delete" }).performClick(nil)
        try await until { store.projects.value != nil && store.project("csv import") == nil }
        try await stage.settle()
        #expect(try await isChosen("Chat", stage))
    }

    @Test(arguments: [enter, escape]) func returnAndEscKeepIt(_ key: UInt16) async throws {
        let (stage, store) = try await open("project:csv import")
        try stage.press(Self.backspace, .command)
        try await until { stage.dialog != nil }
        // Its keys come a moment after it.
        try await until { try stage.dialogParts().buttons.contains { $0.keyEquivalent == "\r" } }
        #expect(stage.dialog?.defaultButtonCell?.title == "Cancel")
        try stage.press(key, [], key == Self.enter ? "\r" : "\u{1B}", inDialog: true)
        try await until { stage.dialog == nil }
        try await Task.sleep(for: .milliseconds(300))
        await store.settled()
        #expect(store.project("csv import") != nil)
    }

    @Test func theMainProjectSaysWhyItStays() async throws {
        let (stage, store) = try await open("project:shop")
        try stage.press(Self.backspace, .command)
        try await until { stage.dialog != nil }
        let (buttons, words) = try stage.dialogParts()
        #expect(buttons.map(\.title) == ["Close"])
        #expect(words.contains("Can't delete shop"), "\(words)")
        #expect(words.contains("It's the main project, which takes the work that names no other."), "\(words)")
        #expect(store.project("shop") != nil)
    }

    /// It went between the question and your yes: that's said, in a dialog
    /// after the first.
    @Test func whatWentWrongAfterYourYesIsSaid() async throws {
        let (stage, store) = try await open("project:csv import")
        try stage.press(Self.backspace, .command)
        try await until { stage.dialog != nil }
        #expect(await store.delete(project: "csv import") == nil)
        try #require(try stage.dialogParts().buttons.first { $0.title == "Delete" }).performClick(nil)
        try await until { try stage.dialog != nil && stage.dialogParts().words.contains("That didn't work") }
        #expect(try stage.dialogParts().words.contains("there's no project `csv import`"))
    }

    /// Where you write, ⌘⌫ deletes what you wrote. With nothing written there's
    /// nothing else it could mean.
    @Test(arguments: ["", "Not this"]) func whatYouWroteComesFirst(_ draft: String) async throws {
        let (stage, store) = try await open("project:csv import")
        store.chat(.project("csv import")).draft = draft
        try await stage.settle()
        try await stage.write()
        try stage.press(Self.backspace, .command)
        try await Task.sleep(for: .milliseconds(600))
        #expect((stage.dialog != nil) == draft.isEmpty)
    }

    @Test(arguments: ["card:83", "waiting", "bot:developer"])
    func onAnotherPageItsKeyDoesNothing(_ place: String) async throws {
        let (stage, _) = try await open(place)
        try stage.press(Self.backspace, .command)
        try await Task.sleep(for: .milliseconds(600))
        #expect(stage.dialog == nil)
    }

    @Test func aCardOpenedOverAProjectIsWhatYoureAt() {
        let whereabouts = Whereabouts()
        for place in [DeskPlace.project("shop"), .board("shop"), .files("shop")] {
            #expect(whereabouts.project(at: place) == "shop")
        }
        #expect(whereabouts.project(at: .chat) == nil && whereabouts.project(at: .bot("qa")) == nil)
        whereabouts.push(.card(83))
        #expect(whereabouts.project(at: .board("shop")) == nil)
        whereabouts.open = [:]
        whereabouts.beside = 83
        #expect(whereabouts.project(at: .board("shop")) == nil)
        whereabouts.show("acme")
        #expect(whereabouts.project(at: .board("shop")) == "shop")
    }

    /// The card is what you're at. Without it, and on another project's
    /// page, the key is for the project again.
    @Test(arguments: [false, true]) func besideACardItsKeyDoesNothing(_ leaves: Bool) async throws {
        let (stage, _) = try await open("board:mobile till")
        let press = { (label: String) in
            let heard = try await stage.heard()
            let button = heard.first { $0.role == "AXButton" && $0.label.contains(label) }
            try #require(button, "\(heard.map(\.label))").press()
            try await stage.settle()
        }
        try await press("#44 ")
        try stage.press(Self.backspace, .command)
        try await Task.sleep(for: .milliseconds(600))
        #expect(stage.dialog == nil)
        try await press(leaves ? "C, checkout" : "#44 ")
        try stage.press(Self.backspace, .command)
        try await until { stage.dialog != nil }
        // Something still goes on in checkout.
        #expect(try stage.dialogParts().words.contains(leaves ? "Can't delete checkout" : "Delete mobile till?"))
    }

    @Test func aProjectsRowHasItInItsMenu() async throws {
        let (stage, _) = try await open("chat")
        let row = try #require(try await stage.heard().first { $0.label.hasPrefix("M, mobile till") })
        let menu = try #require(try stage.menu(at: CGPoint(x: row.frame.midX, y: row.frame.midY)))
        #expect(menu.items.map(\.title) == ["Delete…"])
        menu.performActionForItem(at: 0)
        try await until { stage.dialog != nil }
        #expect(try stage.dialogParts().words.contains("Delete mobile till?"))
    }

    /// `FORGE_SHOTS=<folder>` keeps them.
    @Test(arguments: ["mobile till", "shop"], [ColorScheme.dark, .light])
    func theDialogIsDrawn(_ project: String, _ scheme: ColorScheme) async throws {
        let (stage, _) = try await open("project:\(project)", scheme)
        try stage.press(Self.backspace, .command)
        try await until { stage.dialog != nil }
        try await Task.sleep(for: .milliseconds(500))
        let name = project.replacing(" ", with: "-")
        try stage.dialogPicture().keep("w-delete-\(name)-\(scheme)")
        try stage.picture().keep("w-delete-under-\(name)-\(scheme)")
    }

    /// As when it's deleted in the shell.
    @Test func aWindowLeavesAProjectThatWasDeletedElsewhere() async throws {
        let (stage, store) = try await open("board:csv import")
        #expect(await store.delete(project: "csv import") == nil)
        try await until { store.project("csv import") == nil }
        try await stage.settle()
        #expect(try await isChosen("Chat", stage))
        #expect(stage.dialog == nil)
    }

    @Test func anotherProjectStaysOpen() async throws {
        let (stage, store) = try await open("project:mobile till")
        #expect(await store.delete(project: "csv import") == nil)
        try await until { store.project("csv import") == nil }
        try await stage.settle()
        #expect(try await isChosen("mobile till", stage))
    }
}
#endif
