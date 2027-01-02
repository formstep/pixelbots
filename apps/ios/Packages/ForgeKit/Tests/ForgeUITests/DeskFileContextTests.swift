#if os(macOS)
import ForgeDemo
import ForgeLink
import ForgeText
import ForgeWire
import Foundation
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized)
struct DeskFileContextTests {
    private final class FileLink: DeskLink {
        let chat = StagedLink(isWriting: false)
        let desk = DemoLink()
        let hasFile: Bool
        init(hasFile: Bool = true) { self.hasFile = hasFile }
        var states: AsyncStream<LinkState> { chat.states }
        var notes: AsyncStream<Note> { chat.notes }
        func connect() { chat.connect() }
        func close() { chat.close() }
        func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
            try await chat.call(method, params)
        }
        func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
            if method == .fileGet, !hasFile { throw LinkError.noAnswer }
            return try await desk.call(method, params)
        }
    }

    @Test func chatLinksTrackLoadedFilesAndStayOnThisMac() async throws {
        let demo = try await Demo()
        let catalog = MessageCatalog()
        func links(_ local: Bool) -> MessageNames {
            demo.store.messageNames(includingFiles: local, catalog: catalog)
        }
        let file = MessageDestination.file(project: "shop", name: "refunds-explained.md")
        let brief = MessageDestination.document(project: "shop", id: 7)
        #expect(links(true).destination(for: file.url) == nil)
        demo.store.show([.files(project: "shop"), .documents])
        await demo.session.settled()
        #expect(links(true).destination(for: file.url) == file)
        #expect(links(true).destination(for: brief.url) == brief)
        #expect(links(false).destination(for: file.url) == nil)
        #expect(links(false).destination(for: brief.url) == nil)
        #expect(links(true).destination(for: brief.url) == brief)
    }

    @Test func aDuplicateFileNameLosesItsLinkUntilItIsUniqueAgain() async throws {
        let demo = try await Demo()
        demo.store.show([.files(project: "shop"), .documents])
        await demo.session.settled()
        let file = try #require(demo.store.shelf[files: "shop"].value?.first)
        var document = try #require(demo.store.shelf.documents.value?.first { $0.project == "shop" })
        let catalog = MessageCatalog()
        var input = MessageCatalog.Input(projects: ["shop"], cards: [], bots: [], files: ["shop": [file]])
        let target = MessageDestination.file(project: "shop", name: file.name)
        #expect(catalog.names(for: input).destination(for: target.url) == target)
        document.path = file.name
        input.documents = [document]
        let ambiguous = catalog.names(for: input)
        #expect(ambiguous.destination(for: target.url) == nil)
        #expect(ambiguous.destination(for: MessageDestination.document(project: "shop", id: document.id).url) == nil)
        input.documents = []
        #expect(catalog.names(for: input).destination(for: target.url) == target)
    }

    @Test func onlyTheNumberGoesAlong() async throws {
        let store = try await Demo().store
        let file = FileContext(number: 7, name: "export.md", version: 3)
        let writer = Writer(store, .project("shop"), file: file)
        #expect(writer.whole("  @all stop  ") == "@all stop\nfrom projects · file 7")
        #expect(writer.talk == .project("shop"))
        #expect(writer.whole("Why?") == "Why?\nfrom projects · file 7")
        #expect(Writer(store, .project("shop")).whole("Why?") == "Why?")
        #expect(Writer(store, .page(), file: file).whole("Why?") == "Why?")
        #expect(Writer(store, .chat(.project("shop"), .project), file: file).whole("Why?") == "Why?")
        #expect(Writer(store, .chat(.lead, .factorysChat), file: file).whole("Why?") == "Why?\nfrom projects · file 7")
        let away = try await Demo(link: StagedLink(isWriting: false)).store
        #expect(Writer(away, .project("shop"), file: file).whole("Why?") == "Why?")
    }

    @Test func noLoadedFileHasNoContextOrPrompt() async throws {
        let demo = try await Demo(link: FileLink(hasFile: false))
        let stage = try await Stage(
            DeskFiles(session: demo.session, store: demo.store, project: "shop").environment(\.isDesk, true),
            of: demo.session, Setting(name: "desk", screen: CGSize(width: 1_180, height: 780)))
        try await until { demo.store.shelf[files: "shop"].value != nil }
        let file = try #require(demo.store.shelf[files: "shop"].value?.first)
        let params = FileParams(factory: demo.store.id, project: "shop", name: file.name)
        try await until { demo.store.shelf[file: params].problem != nil }
        #expect(try await !stage.heard().contains { $0.label.hasPrefix("With ") || $0.label == "Send" })
    }

    @Test func aPhoneNeverAddsFileContext() async throws {
        let local = FileLink()
        let demo = try await Demo(link: local)
        let whereabouts = Whereabouts()
        whereabouts.show(demo.store.id)
        whereabouts.draft = "Why?"
        let stage = try await Stage(
            Dock(hint: .project("shop"), writer: Writer(demo.store, .project("shop"),
                file: FileContext(number: 7, name: "export.md", version: 3)),
                room: 874, head: 0, hasSafeFoot: true, isRaised: .constant(false))
                .environment(whereabouts),
            of: demo.session, Setting(name: "phone", screen: CGSize(width: 402, height: 874)))
        #expect(try await !stage.heard().contains { $0.label.hasPrefix("With ") || $0.label == "Remove file" })
        try #require(try await stage.heard().first { $0.label == "Send" && $0.isOn }).press()
        try await until { try !local.chat.posts.isEmpty }
        #expect(try local.chat.posts.last?.text == "Why?")
    }

    @Test func aLoadedReaderHandsContextToChatAndRemovalChangesPreviewAndPost() async throws {
        let local = FileLink()
        let link = local.chat
        let demo = try await Demo(link: local)
        let stage = try await Stage(
            DeskView(session: demo.session, opening: "files:shop"),
            of: demo.session, Setting(name: "desk", screen: CGSize(width: 1_180, height: 780), foot: 0, head: 0))
        try await until { demo.store.shelf[files: "shop"].value != nil }
        let info = try #require(demo.store.shelf[files: "shop"].value?.first)
        let params = FileParams(factory: demo.store.id, project: "shop", name: info.name)
        try await until { demo.store.shelf[file: params].value != nil }
        let file = try #require(demo.store.shelf[file: params].value)
        #expect(try await !stage.heard().contains { $0.role == "AXTextField" && $0.label.hasPrefix("Write") })
        try #require(try await stage.heard().first { $0.label == "Talk about shop" }).press()
        demo.store.chat(.lead).draft = "Why?"
        try await until { try link.previews.contains { $0.text == "Why?\nfrom projects · file \(info.number)" } }
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("With \(info.name) · Version \(file.shown.version)") })
        try #require(heard.first { $0.label == "Remove file" && $0.role == "AXButton" }).press()
        try await until { try link.previews.last?.text == "Why?" }
        try #require(try await stage.heard().first { $0.label == "Send" && $0.isOn }).press()
        try await until { try !link.posts.isEmpty }
        #expect(try link.posts.last?.text == "Why?")
        #expect(try link.posts.last?.channel == "all")
        // Leaving it out covers one message, not every later one.
        #expect(try await stage.heard().contains { $0.label == "Remove file" })
        demo.store.chat(.lead).draft = "@all stop"
        try #require(try await stage.heard().first { $0.label == "Send" && $0.isOn }).press()
        try await until { try link.posts.count == 2 }
        #expect(try link.posts.last?.text == "@all stop\nfrom projects · file \(info.number)")
    }

    @Test func knowledgeHasNoFileContextOrPromise() async throws {
        let demo = try await Demo()
        let stage = try await Stage(
            DeskKnowledge(session: demo.session, store: demo.store).environment(\.isDesk, true),
            of: demo.session, Setting(name: "desk", screen: CGSize(width: 1_180, height: 780)))
        try await until { demo.store.shelf.documents.value != nil }
        let document = try #require(Knowledge(demo.store.shelf.documents.value ?? []).first)
        try await until { demo.store.shelf[document: document.id].value != nil }
        #expect(try await !stage.heard().contains { $0.label.hasPrefix("With ") || $0.label == "Remove file" })
    }
}
#endif
