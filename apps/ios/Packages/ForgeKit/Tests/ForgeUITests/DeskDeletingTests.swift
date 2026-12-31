#if os(macOS)
import AppKit
import ForgeDemo
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI

/// The made-up factory, where a call about deleting fails.
private final class FailingLink: DeskLink {
    private let demo = DemoLink(hasPast: true)
    private let failing: DeskMethod
    private let error: LinkError

    init(_ failing: DeskMethod, _ error: LinkError) { (self.failing, self.error) = (failing, error) }

    /// As forged refuses it where Git can't commit a card's work.
    static func uncommitted() throws -> FailingLink {
        let json = """
            {"code": 4, "message": "`forge card show 44` says why",
             "data": {"in_the_way": "uncommitted", "card": 44}}
            """
        return FailingLink(.projectDeletion, .refused(try Wire.decode(RpcError.self, from: Data(json.utf8))))
    }

    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    func connect() { demo.connect() }
    func close() { demo.close() }
    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        try await demo.call(method, params)
    }
    func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        if method == failing { throw error }
        return try await demo.call(method, params)
    }
}

/// Deleting the open project in the Mac app's window: ⌘⌫, the system's own
/// dialog, and where the window goes after.
@MainActor
@Suite(.serialized, .timeLimit(.minutes(2))) struct DeskDeletingTests {
    private static let window = Setting(name: "desk", screen: CGSize(width: 1_180, height: 780), foot: 0, head: 0)
    private static let backspace: UInt16 = 51
    private nonisolated static let enter: UInt16 = 36
    private nonisolated static let escape: UInt16 = 53

    private func open(
        _ place: String, _ scheme: ColorScheme = .dark, link: any DeskLink = DemoLink(hasPast: true)
    ) async throws -> (Stage, FactoryStore) {
        let session = Session(link: link, clock: .demo(), grace: .zero)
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
        #expect(await store.delete(.project("csv import")) == nil)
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

    @Test(arguments: ["card:83", "waiting", "chat"])
    func onAnotherPageItsKeyDoesNothing(_ place: String) async throws {
        let (stage, _) = try await open(place)
        try stage.press(Self.backspace, .command)
        try await Task.sleep(for: .milliseconds(600))
        #expect(stage.dialog == nil)
    }

    @Test func aCardOpenedOverAProjectOrABotIsWhatYoureAt() {
        let whereabouts = Whereabouts()
        for place in [DeskPlace.project("shop"), .board("shop"), .files("shop")] {
            #expect(whereabouts.deletable(at: place) == .project("shop"))
        }
        for place in [DeskPlace.bot("qa"), .memory("qa"), .about("qa")] {
            #expect(whereabouts.deletable(at: place) == .bot("qa"))
        }
        #expect(whereabouts.deletable(at: .chat) == nil)
        whereabouts.push(.card(83))
        #expect(whereabouts.deletable(at: .board("shop")) == nil && whereabouts.deletable(at: .bot("qa")) == nil)
        whereabouts.open = [:]
        whereabouts.beside = 83
        #expect(whereabouts.deletable(at: .board("shop")) == nil)
        whereabouts.show("acme")
        #expect(whereabouts.deletable(at: .board("shop")) == .project("shop"))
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

    // MARK: A bot

    @Test(arguments: ["bot:reviewer", "memory:reviewer", "about:reviewer"])
    func theOpenBotIsDeletedOnceYouSaidSo(_ place: String) async throws {
        let (stage, store) = try await open(place)
        let look = try #require(store.looks["reviewer"])
        try stage.press(Self.backspace, .command)
        try await until { stage.dialog != nil }
        let (buttons, words) = try stage.dialogParts()
        #expect(buttons.map(\.title).sorted() == ["Cancel", "Delete"])
        #expect(words.contains("Delete reviewer?"), "\(words)")
        #expect(words.contains { $0.hasPrefix("This can't be undone. ") }, "\(words)")
        let isThere = { store.bots.value?.contains { $0.id == "reviewer" } }
        #expect(isThere() == true)
        try #require(buttons.first { $0.title == "Delete" }).performClick(nil)
        try await until { isThere() == false }
        try await stage.settle()
        #expect(try await isChosen("Chat", stage))
        #expect(store.looks["reviewer"] == look, "what it did keeps its face")
    }

    @Test func theLeadSaysWhyItStays() async throws {
        let (stage, _) = try await open("bot:lead")
        try stage.press(Self.backspace, .command)
        try await until { stage.dialog != nil }
        let (buttons, words) = try stage.dialogParts()
        #expect(buttons.map(\.title) == ["Close"])
        #expect(words.contains("Can't delete lead"), "\(words)")
        #expect(words.contains("It leads the factory. Make another bot the lead first."), "\(words)")
    }

    /// The same system dialog lists every reference whole, including names
    /// long enough to wrap. It is a refusal, with Close as its only action.
    @Test(arguments: [ColorScheme.dark, .light], [DeskMethod.botDeletion, .botDelete])
    func everyReferenceIsDrawnInTheRefusal(_ scheme: ColorScheme, _ method: DeskMethod) async throws {
        let routines = (1...8).map { "nightly-integration-after-commit-\($0)" }
        let workflows = (1...4).map { "release-verification-with-review-\($0)" }
        let policies = ["review-limits", "release-approval-limits"]
        let json = try JSONSerialization.data(withJSONObject: [
            "code": 4, "message": "change every reference first",
            "data": ["in_the_way": "references", "references": [
                "routines": routines, "workflows": workflows, "policies": policies,
            ]],
        ])
        let error = try Wire.decode(RpcError.self, from: json)
        let (stage, store) = try await open("bot:reviewer", scheme, link: FailingLink(method, .refused(error)))
        try stage.press(Self.backspace, .command)
        try await until { stage.dialog != nil }
        if method == .botDelete {
            try #require(try stage.dialogParts().buttons.first { $0.title == "Delete" }).performClick(nil)
            try await until { try stage.dialog != nil && stage.dialogParts().buttons.map(\.title) == ["Close"] }
        }
        let (buttons, words) = try stage.dialogParts()
        #expect(buttons.map(\.title) == ["Close"])
        #expect(words.contains("Can't delete reviewer"))
        let expected = "Ask a bot to change these so they no longer name reviewer:\n\n"
            + "Routines: \(routines.joined(separator: ", "))\n"
            + "Workflows: \(workflows.joined(separator: ", "))\nPolicies: \(policies.joined(separator: ", "))"
        #expect(words.contains(expected), "\(words)")
        #expect(store.bots.value?.contains { $0.id == "reviewer" } == true)
        try stage.dialogPicture().keep("w-delete-references-\(scheme)")
        try #require(buttons.first).performClick(nil)
        try await until { stage.dialog == nil }
        #expect(store.bots.value?.contains { $0.id == "reviewer" } == true)
    }

    /// One at work has a row, one that's free only its face.
    @Test(arguments: [("developer", "Can't delete developer"), ("reviewer", "Delete reviewer?")])
    func aBotHasItInItsMenuWhereverItStands(_ bot: String, _ title: String) async throws {
        let (stage, _) = try await open("chat")
        let at = try #require(
            try await stage.heard().first { $0.role == "AXButton" && $0.label.hasPrefix(bot) && $0.frame.minX < 260 })
        let menu = try #require(try stage.menu(at: CGPoint(x: at.frame.midX, y: at.frame.midY)))
        #expect(menu.items.map(\.title) == ["Delete…"])
        menu.performActionForItem(at: 0)
        try await until { stage.dialog != nil }
        #expect(try stage.dialogParts().words.contains(title))
    }

    /// `FORGE_SHOTS=<folder>` keeps them.
    @Test(
        arguments: ["project:mobile till", "project:shop", "bot:reviewer", "bot:designer", "bot:lead"],
        [ColorScheme.dark, .light])
    func theDialogIsDrawn(_ place: String, _ scheme: ColorScheme) async throws {
        let (stage, _) = try await open(place, scheme)
        try stage.press(Self.backspace, .command)
        try await until { stage.dialog != nil }
        try await Task.sleep(for: .milliseconds(500))
        let name = String(place.drop { $0 != ":" }.dropFirst()).replacing(" ", with: "-")
        try stage.dialogPicture().keep("w-delete-\(name)-\(scheme)")
        try stage.picture().keep("w-delete-under-\(name)-\(scheme)")
    }

    /// Asks for mobile till, and says yes if it may.
    private func sayYes(_ scheme: ColorScheme = .dark, link: any DeskLink) async throws -> Stage {
        let (stage, _) = try await open("project:mobile till", scheme, link: link)
        try stage.press(Self.backspace, .command)
        try await until { stage.dialog != nil }
        if let delete = try stage.dialogParts().buttons.first(where: { $0.title == "Delete" }) {
            delete.performClick(nil)
            try await until { try stage.dialog != nil && stage.dialogParts().buttons.map(\.title) == ["Close"] }
        }
        try await Task.sleep(for: .milliseconds(500))
        return stage
    }

    @Test(arguments: [ColorScheme.dark, .light])
    func workThatCantBeCommittedIsForItsBot(_ scheme: ColorScheme) async throws {
        let stage = try await sayYes(scheme, link: FailingLink.uncommitted())
        let (buttons, words) = try stage.dialogParts()
        #expect(buttons.map(\.title) == ["Close"])
        #expect(words.contains("Can't delete mobile till"), "\(words)")
        let why =
            "Card #44 has work that can't be committed, and it would be lost. The card says why. "
            + "Ask its bot there to put that right, then try again."
        #expect(words.contains(why), "\(words)")
        try stage.dialogPicture().keep("w-delete-uncommitted-\(scheme)")
    }

    @Test(arguments: [ColorScheme.dark, .light])
    func withoutAnAnswerToYourYesItIsntKnown(_ scheme: ColorScheme) async throws {
        let stage = try await sayYes(scheme, link: FailingLink(.projectDelete, .noAnswer))
        let (buttons, words) = try stage.dialogParts()
        #expect(buttons.map(\.title) == ["Close"])
        #expect(words.contains("Not known yet"), "\(words)")
        let why =
            "Forge didn't answer, so mobile till may be deleted or not. "
            + "If it's still in the list in a few minutes, try again."
        #expect(words.contains(why), "\(words)")
        try stage.dialogPicture().keep("w-delete-unknown-\(scheme)")
    }

    /// On this Mac it's Forge that doesn't answer, not "your Mac".
    @Test(arguments: [
        (DeskMethod.projectDeletion, LinkError.noAnswer, "Can't delete mobile till", "Forge didn't answer."),
        (.projectDelete, .notConnected, "That didn't work", "Forge isn't reached."),
    ])
    func aFailureNamesForge(_ method: DeskMethod, _ error: LinkError, _ title: String, _ why: String) async throws {
        let words = try await sayYes(link: FailingLink(method, error)).dialogParts().words
        #expect(words.contains(title) && words.contains(why), "\(words)")
    }

    /// As when it's deleted in the shell.
    @Test func aWindowLeavesAProjectThatWasDeletedElsewhere() async throws {
        let (stage, store) = try await open("board:csv import")
        #expect(await store.delete(.project("csv import")) == nil)
        try await until { store.project("csv import") == nil }
        try await stage.settle()
        #expect(try await isChosen("Chat", stage))
        #expect(stage.dialog == nil)
    }

    @Test func anotherProjectStaysOpen() async throws {
        let (stage, store) = try await open("project:mobile till")
        #expect(await store.delete(.project("csv import")) == nil)
        try await until { store.project("csv import") == nil }
        try await stage.settle()
        #expect(try await isChosen("mobile till", stage))
    }
}
#endif
