import AppKit
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// The approved Mac picture-test stand-in must still edit and report focus.
/// The iPhone's actual SwiftUI TextField has separate native regressions.
@MainActor @Suite(.serialized)
struct MacDraftTests {
    @Test(arguments: [Tabs.projects, .waiting])
    func theMacStandInKeepsEditingAcrossTextSizes(tab: Tabs) async throws {
        let link = StagedLink()
        link.refuse(.channelPreview, "not now")
        let session = try await Demo(link: link).session
        let whereabouts = Whereabouts()
        whereabouts.tap(tab)
        let draft = (1...8).map { "row \($0)" }.joined(separator: "\n")
        whereabouts.draft = draft
        let sizing = DraftSizing()
        let stage = try await Stage(
            DraftSizing.Screen(session: session, tab: tab, sizing: sizing), of: session,
            .dark, whereabouts)
        let field = try stage.draftField()
        try await stage.write()
        let editor = try #require(field.currentEditor() as? NSTextView)
        let replace = NSRange(location: 2, length: 3)
        var edited = (draft as NSString).replacingCharacters(in: replace, with: "edited")
        editor.insertText("edited", replacementRange: replace)
        try await until { whereabouts.draft == edited }
        let cursor = editor.selectedRange()
        edited = (edited as NSString).replacingCharacters(in: cursor, with: "\n")
        editor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        try await until { whereabouts.draft == edited }
        let selection = NSRange(location: 3, length: 4)
        editor.setSelectedRange(selection)

        for size in [DynamicTypeSize.large, .accessibility3, .accessibility5, .large] {
            sizing.size = size
            try await stage.settle()
            #expect(try stage.draftField() === field)
            #expect(field.currentEditor() === editor)
            #expect(field.window?.firstResponder === editor)
            #expect(editor.selectedRange() == selection)
            #expect(field.font?.pointSize == Measures(size).body.size)
            #expect(editor.font?.pointSize == Measures(size).body.size)
            #expect(editor.string == edited)
            #expect(field.stringValue == edited)
            #expect(whereabouts.draft == edited)
            // This is the dock's FocusState, not just AppKit's responder.
            #expect(try await !stage.heard().contains { $0.role == "AXTabGroup" })
        }

        // Sending or restoring a draft can change the binding from outside
        // the native editor, without losing focus or replacing that editor.
        whereabouts.draft = "restored"
        try await stage.settle()
        #expect(editor.string == "restored")
        #expect(field.stringValue == "restored")
        #expect(field.currentEditor() === editor)
        try stage.putAway()
        try await stage.settle()
        #expect(field.currentEditor() == nil)
        #expect(whereabouts.draft == "restored")
        #expect(try await stage.heard().contains { $0.role == "AXTabGroup" })
    }
}
