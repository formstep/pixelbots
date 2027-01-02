import SwiftUI
import Testing
@testable import ForgeStore
@testable import ForgeUI

extension Pictures {
    @Test func theDockHasASolidGroundBehindItsControls() async throws {
        let demo = try await Demo()
        for scene in [Scene.chats, .projects, .bots, .shop] {
            let stage = try await stage(scene, demo.session, .dark)
            try await stage.scroll()
            let heard = try await stage.heard()
            let bar = try #require(heard.first { $0.role == "AXTabGroup" }).frame
            let picture = try stage.picture()
            // No list words cross the clear strip above and below the tabs.
            for y in [bar.minY - Space.xs, bar.maxY + Space.xs] {
                let strip = CGRect(x: 0, y: y, width: 402, height: Space.hair)
                #expect(picture.isOnly(.canvas, in: strip), "\(scene)")
            }
            try picture.keep("phone-dock-\(scene.name)-dark")
        }
    }

    @Test func thePromptKeepsItsDraftAndGrowsWhileWriting() async throws {
        let demo = try await Demo()
        let whereAt = Whereabouts()
        whereAt.questions(in: demo.store).later()
        let text = String(repeating: "one line of words\n", count: 8)
        demo.store.chat(.lead).draft = text
        let stage = try await Stage(FirstScreen(session: demo.session, tab: .chats),
            of: demo.session, .dark.with { $0.foot = Setting.keyboard }, whereAt)
        try await stage.write()
        let heard = try await stage.heard()
        #expect(!heard.contains { $0.role == "AXTabGroup" })
        #expect(heard.contains { $0.value == text })
        #expect(demo.store.chat(.lead).draft == text)
        #expect(try stage.picture().promptHeight(.dark) > Phone.promptHeight)
        let field = try #require(heard.first { $0.role == "AXTextField" })
        let send = try #require(heard.first { $0.label == "Send" && $0.role == "AXButton" })
        #expect(field.frame.maxY <= send.frame.minY)
        #expect(field.frame.maxX > send.frame.midX)
    }
}
