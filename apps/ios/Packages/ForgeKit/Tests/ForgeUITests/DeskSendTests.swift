import AppKit
import ForgeText
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// What Return does with what's in the prompt.
@MainActor @Suite(.serialized)
struct DeskSendTests {
    private struct Went {
        var posts: [String]
        var draft: String
        var ran: [Called]
        var opened: [Reference]
    }

    private func enter(_ text: String, onDesk: Bool, refusing why: String? = nil) async throws -> Went {
        let link = StagedLink(isWriting: false)
        let demo = try await Demo(link: link)
        let whereabouts = Whereabouts()
        let writer = Writer(demo.store, .chat(.lead, .factorysChat))
        let chat = demo.store.chat(.lead)
        chat.draft = text
        var ran: [Called] = []
        var opened: [Reference] = []
        let dock = Dock(
            hint: .lead("lead"), writer: writer, room: 600, head: 0,
            hasSafeFoot: true, isRaised: .constant(false)
        )
        .environment(whereabouts)
        .environment(\.isDesk, onDesk)
        .environment(\.openReference, Handed { @MainActor reference in opened.append(reference) })
        .environment(\.run, Handed { called, _ in
            ran.append(called)
            return why
        })
        let window = NSWindow(
            contentRect: CGRect(x: 0, y: 0, width: 700, height: 600), styleMask: [.titled],
            backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: dock)
        defer { window.contentView = nil }
        window.layoutIfNeeded()
        let field = try #require(window.contentView?.field)
        window.makeFirstResponder(field)
        try await until { field.currentEditor() != nil }
        try #require(field.currentEditor() as? NSTextView)
            .doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try await until { try !opened.isEmpty || !ran.isEmpty || !link.posts.isEmpty || chat.draft == text }
        try await Task.sleep(for: .milliseconds(100))
        return Went(posts: try link.posts.map(\.text), draft: chat.draft, ran: ran, opened: opened)
    }

    @Test func aCommandIsDoneAndNotSent() async throws {
        let went = try await enter("/new-project a shop", onDesk: true)
        #expect(went.ran == [Called(.newProject, "a shop")] && went.posts.isEmpty && went.draft == "")
    }

    @Test(arguments: ["/quit", "/new-project", "/board nowhere"])
    func whatIsNoCommandStaysInThePrompt(text: String) async throws {
        let went = try await enter(text, onDesk: true)
        #expect(went.ran.isEmpty && went.posts.isEmpty && went.draft == text)
    }

    @Test func oneThatCantBeDoneStaysInThePrompt() async throws {
        let went = try await enter("/new-bot tests it", onDesk: true, refusing: "No bot may.")
        #expect(went.posts.isEmpty && went.draft == "/new-bot tests it")
    }

    @Test func aBareReferenceOpensAndEmbeddedReferencesGoAsText() async throws {
        let card = try await enter("#83", onDesk: true)
        #expect(card.opened == [.card(83)] && card.posts.isEmpty && card.draft.isEmpty)
        let project = try await enter("#shop", onDesk: true)
        #expect(project.opened == [.project("shop")] && project.posts.isEmpty && project.draft.isEmpty)
        let message = try await enter("About #83", onDesk: true)
        #expect(message.opened.isEmpty && message.posts == ["About #83"])
    }

    @Test func clickingAReferenceOnlyOpensWhenItIsTheWholePrompt() async throws {
        let link = StagedLink(isWriting: false)
        let demo = try await Demo(link: link)
        let chat = demo.store.chat(.lead)
        var opened: [Reference] = []
        let dock = Dock(
            hint: .lead("lead"), writer: Writer(demo.store, .chat(.lead, .factorysChat)),
            room: 780, head: 0, hasSafeFoot: true, isRaised: .constant(false))
            .environment(\.isDesk, true)
            .environment(\.openReference, Handed { @MainActor reference in opened.append(reference) })
        chat.draft = "About #83"
        let stage = try await Stage(dock, of: demo.session,
            Setting(name: "mac", screen: CGSize(width: 700, height: 780)))
        try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.contains("#83") }).press()
        #expect(chat.draft == "About #83 " && opened.isEmpty)
        #expect(try link.posts.isEmpty)
        chat.draft = "#83"
        try await stage.settle()
        try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.contains("#83") }).press()
        #expect(opened == [.card(83)] && chat.draft.isEmpty)
        #expect(try link.posts.isEmpty)
    }

    @Test func aPhoneStillSendsAReferenceAsText() async throws {
        let link = StagedLink(isWriting: false)
        let demo = try await Demo(link: link)
        demo.store.chat(.lead).draft = "#83"
        var opened: [Reference] = []
        let dock = Dock(
            hint: .lead("lead"), writer: Writer(demo.store, .chat(.lead, .factorysChat)),
            room: 780, head: 0, hasSafeFoot: true, isRaised: .constant(false))
            .environment(\.openReference, Handed { @MainActor reference in opened.append(reference) })
        let stage = try await Stage(dock, of: demo.session,
            Setting(name: "phone", screen: CGSize(width: 402, height: 874)))
        try #require(try await stage.heard().first { $0.label == "Send" && $0.isOn }).press()
        try await until { try !link.posts.isEmpty }
        #expect(try link.posts.map(\.text) == ["#83"] && opened.isEmpty)
    }

    @Test func aPhoneInsertsAChipWithoutOpeningOrSending() async throws {
        let link = StagedLink(isWriting: false)
        let demo = try await Demo(link: link)
        let chat = demo.store.chat(.lead)
        chat.draft = "#"
        let stage = try await Stage(
            ChatScreen(session: demo.session, store: demo.store, talk: .lead), of: demo.session,
            Setting(name: "phone", screen: CGSize(width: 402, height: 874)))
        try #require(try await stage.heard().first { $0.label == "#83" && $0.isOn }).press()
        #expect(chat.draft == "#83 ")
        #expect(try link.posts.isEmpty)
    }

    @Test func aPathIsAMessage() async throws {
        let went = try await enter("/Users/me/x is it", onDesk: true)
        #expect(went.ran.isEmpty && went.posts == ["/Users/me/x is it"])
    }
}

extension NSView {
    fileprivate var field: NSTextField? {
        if let field = self as? NSTextField, field.isEditable { return field }
        return subviews.lazy.compactMap(\.field).first
    }
}
