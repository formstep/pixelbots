#if os(macOS)
import Foundation
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized)
struct DeskReferencePreviewTests {
    @Test(arguments: [false, true], [ColorScheme.dark, .light])
    func referenceSuggestionsKeepTheRecipientPreview(inFiles: Bool, scheme: ColorScheme) async throws {
        let demo = try await Demo()
        let whereabouts = Whereabouts()
        let text = "@tester Check #83"
        demo.store.chat(.lead).draft = text
        let screen = Group {
            if inFiles {
                DeskView(session: demo.session, opening: "files:shop")
            } else {
                ChatScreen(session: demo.session, store: demo.store, talk: .lead)
            }
        }
        .environment(\.isDesk, true)
        let stage = try await Stage(screen, of: demo.session,
            Setting(name: "desk", scheme: scheme, screen: CGSize(width: 1_180, height: 780), foot: 0, head: 0),
            whereabouts)
        // The loaded reader and the debounced preview must both have arrived.
        if inFiles {
            try await until { demo.store.shelf[files: "shop"].value != nil }
            let info = try #require(demo.store.shelf[files: "shop"].value?.first)
            try await until {
                demo.store.shelf[file: .init(factory: demo.store.id, project: "shop", name: info.name)].value != nil
            }
            #expect(try await !stage.heard().contains { $0.role == "AXTextField" && $0.label.hasPrefix("Write") })
            try #require(try await stage.heard().first { $0.label == "Talk about shop" }).press()
            demo.store.chat(.lead).draft = text
        }
        try await Task.sleep(for: .milliseconds(700))
        let heard = try await stage.heard()
        try stage.picture().keep("reference-preview-\(inFiles ? "files" : "chat")-\(scheme)")
        #expect(heard.contains { $0.role == "AXButton" && $0.label.contains("#83") })
        #expect(heard.contains { $0.label.contains("Sending starts tester") })
        #expect(heard.contains { $0.label == "Send" && $0.isOn })
        if inFiles {
            #expect(heard.contains { $0.label.hasPrefix("With ") })
            #expect(heard.contains { $0.label == "Remove file" })
        }
    }
}
#endif
