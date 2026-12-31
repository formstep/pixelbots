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
    }

    private func enter(_ text: String, onDesk: Bool, refusing why: String? = nil) async throws -> Went {
        let link = StagedLink(isWriting: false)
        let demo = try await Demo(link: link)
        let whereabouts = Whereabouts()
        let writer = Writer(demo.store, .chat(.lead, .factorysChat))
        let chat = demo.store.chat(.lead)
        chat.draft = text
        var ran: [Called] = []
        let dock = Dock(
            hint: .lead("lead"), writer: writer, canSend: true, room: 600, head: 0,
            hasSafeFoot: true, isRaised: .constant(false)
        )
        .environment(whereabouts)
        .environment(\.isDesk, onDesk)
        .environment(\.run) { called, _ in
            ran.append(called)
            return why
        }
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
        try await until { try !ran.isEmpty || !link.posts.isEmpty || chat.draft == text }
        try await Task.sleep(for: .milliseconds(100))
        return Went(posts: try link.posts.map(\.text), draft: chat.draft, ran: ran)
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
