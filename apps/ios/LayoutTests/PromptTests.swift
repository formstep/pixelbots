import SwiftUI
import XCTest

@testable import ForgeUI

/// The phone's field, not AppKit's stand-in in ForgeKit's picture tests.
@MainActor
final class PromptTests: XCTestCase {
    /// Both directions, on one live field, without touching the draft.
    func testDraftFollowsTextSize() async throws {
        let link = StagedLink()
        link.refuse(.channelPreview, "not now")
        let session = try await Demo(link: link).session
        for scheme in [ColorScheme.dark, .light] {
            for tab in [Tabs.projects, .waiting] {
                for draft in ["row", "row\nrow", Self.long] {
                    let stage = try PhoneStage(session, tab: tab, draft: draft, scheme: scheme)
                    defer { stage.close() }
                    let first = try await stage.field()
                    for size in Self.sizes {
                        stage.size = size
                        try await stage.settle(size: size, isWriting: false)
                        let field = try await stage.field()
                        XCTAssertTrue(first === field, "Resizing must not remake the field")
                        XCTAssertEqual(field.text, draft)
                        XCTAssertEqual(stage.whereabouts.draft, draft)
                        XCTAssertFalse(field.isFirstResponder)
                        if draft == Self.long {
                            stage.keep("\(tab)-rest-\(scheme)-\(size)", in: self)
                        }
                    }
                }
            }
        }
    }

    func testEditingKeepsFocusSelectionAndItsLineLimit() async throws {
        let link = StagedLink()
        link.refuse(.channelPreview, "not now")
        let session = try await Demo(link: link).session
        for tab in [Tabs.projects, .waiting] {
            let stage = try PhoneStage(session, tab: tab, draft: Self.long, scheme: .dark)
            defer { stage.close() }
            let first = try await stage.field()
            XCTAssertTrue(first.becomeFirstResponder())
            let selection = NSRange(location: 2, length: 5)
            first.selectedRange = selection
            for size in Self.sizes {
                stage.size = size
                try await stage.settle(size: size, isWriting: true)
                let field = try await stage.field()
                XCTAssertTrue(first === field)
                XCTAssertTrue(field.isFirstResponder)
                XCTAssertEqual(field.selectedRange, selection)
                XCTAssertEqual(field.text, Self.long)
                XCTAssertEqual(stage.whereabouts.draft, Self.long)
                stage.keep("\(tab)-editing-\(size)", in: self)
            }
            XCTAssertTrue(first.resignFirstResponder())
            try await stage.settle(size: .large, isWriting: false)
            XCTAssertEqual(stage.whereabouts.draft, Self.long)
        }
    }

    private static let long = (1...8).map { "row \($0)" }.joined(separator: "\n") + " End"
    private static let sizes: [DynamicTypeSize] = [
        .large, .accessibility3, .accessibility5, .large, .accessibility5, .accessibility3, .large,
    ]
}
