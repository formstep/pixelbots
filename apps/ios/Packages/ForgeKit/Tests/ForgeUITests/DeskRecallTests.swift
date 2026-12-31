#if os(macOS)
import AppKit
import ForgeText
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized)
struct DeskRecallTests {
    @Test func nativeArrowsRecallWithoutSendingAndLeaveTheCursorAtTheEnd() async throws {
        let link = StagedLink(isWriting: false)
        let demo = try await Demo(link: link)
        demo.store.want(.chat(.project("shop")))
        await demo.session.settled()
        let chat = demo.store.chat(.project("shop"))
        let mine = chat.messages.reversed().filter { $0.authorKind == .known(.you) }.map(\.text)
        try #require(mine.count >= 2)
        let writer = Writer(demo.store, .chat(.project("shop"), .project))
        var opened: [Reference] = []
        let window = NSWindow(
            contentRect: CGRect(x: 0, y: 0, width: 700, height: 600), styleMask: [.titled],
            backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView:
            Dock(hint: .project("shop"), writer: writer, room: 600, head: 0,
                 hasSafeFoot: true, isRaised: .constant(false))
                .environment(Whereabouts()).environment(\.isDesk, true)
                .environment(\.openReference, Handed { @MainActor reference in opened.append(reference) }))
        defer { window.contentView = nil }
        window.layoutIfNeeded()
        let field = try #require(window.contentView?.recallField)
        window.makeFirstResponder(field)
        try await until { field.currentEditor() != nil }
        try await Task.sleep(for: .milliseconds(200))
        let editor = try #require(field.currentEditor() as? NSTextView)
        try await press(126, in: window)
        #expect(chat.draft == mine[0])
        #expect(editor.selectedRange() == NSRange(location: mine[0].utf16.count, length: 0))
        try await press(126, in: window)
        #expect(chat.draft == mine[1])
        try await press(125, in: window)
        #expect(chat.draft == mine[0])
        try await press(125, in: window)
        #expect(chat.draft.isEmpty)
        #expect(try link.posts.isEmpty)
        // Ordinary editing ends recall. Arrows must no longer replace it.
        try await press(126, in: window)
        editor.insertText("changed", replacementRange: NSRange(location: 0, length: editor.string.utf16.count))
        try await Task.sleep(for: .milliseconds(100))
        try await press(126, in: window)
        #expect(chat.draft == "changed")
        #expect(try link.posts.isEmpty)
        // The open pop-up gets arrows before recall; Tab only fills it.
        chat.draft = "#"
        try await Task.sleep(for: .milliseconds(300))
        await demo.session.settled()
        let offers = try #require(Offers(for: "#", bots: [],
            projects: (demo.store.projects.value ?? []).map(\.name), cards: demo.store.referenceCards))
        let last = try #require(offers.items.last)
        try await press(126, in: window)
        #expect(chat.draft == "#")
        try await press(48, in: window)
        #expect(chat.draft == offers.text(taking: last))
        #expect(try opened.isEmpty && link.posts.isEmpty)
        try #require(field.currentEditor() as? NSTextView)
            .doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try await Task.sleep(for: .milliseconds(100))
        #expect(opened.count == 1 && chat.draft.isEmpty)
        #expect(try link.posts.isEmpty)
    }

    private func press(_ key: UInt16, in window: NSWindow) async throws {
        let event = try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
            windowNumber: window.windowNumber, context: nil, characters: key == 36 ? "\r" : "",
            charactersIgnoringModifiers: key == 36 ? "\r" : "", isARepeat: false, keyCode: key))
        NSApplication.shared.sendEvent(event)
        try await Task.sleep(for: .milliseconds(150))
    }
}

extension NSView {
    fileprivate var recallField: NSTextField? {
        if let field = self as? NSTextField, field.isEditable { return field }
        return subviews.lazy.compactMap(\.recallField).first
    }
}
#endif
