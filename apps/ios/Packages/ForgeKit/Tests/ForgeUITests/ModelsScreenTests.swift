import SwiftUI
import Synchronization
import Testing
@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized)
struct ModelsScreenTests {
    private func preview(_ note: String?) -> String {
        "{\"mentioned\":false,\"channel\":\"all\",\"runs\":[],\"note\":\(note.map { "\"\($0)\"" } ?? "null"),\"unknown_mentions\":[]}"
    }

    @Test func pushedPageCreatesItsEditor() async throws {
        let link = StagedLink(answers: [.channelPreview: preview(":model default")], isWriting: false)
        let demo = try await Demo(link: link)
        let stage = try await Stage(
            ModelsDestination(session: demo.session, store: demo.store, name: "acme"),
            of: demo.session, .dark)
        var said: [String] = []
        for _ in 0..<100 where !said.contains(":model default") {
            said = try await stage.heard().map(\.label)
            if !said.contains(":model default") { try await Task.sleep(for: .milliseconds(10)) }
        }
        #expect(said.contains(":model default"))
    }

    @Test func pushedPageReportsContentHeightAtEachTextSize() async throws {
        let link = StagedLink(answers: [.channelPreview: preview(":model codex gpt-6.1-sol")], isWriting: false)
        let demo = try await Demo(link: link)
        for setting in [Setting.dark, .largest, .ax5] {
            let editor = demo.store.editModels()
            await editor.reload()
            let height = Mutex<CGFloat?>(nil)
            let stage = try await Stage(
                ModelsScreen(session: demo.session, name: "acme", editor: editor)
                    .onPreferenceChange(SheetPageHeight.self) { measured in
                        height.withLock { $0 = measured }
                    },
                of: demo.session, setting)
            try await stage.settle()
            let measured = try #require(height.withLock { $0 })
            #expect(measured > 0)
            if setting.size == .large {
                #expect(measured < setting.screen.height)
            } else {
                // Report the whole page, not the clipped scroll viewport.
                #expect(measured > setting.screen.height)
            }
        }
    }

    @Test func aReadFailurePrecedesTheActions() async throws {
        let link = StagedLink(isWriting: false)
        let demo = try await Demo(link: link)
        link.refuse(.channelPreview, "Your Mac didn't answer.")
        let editor = demo.store.editModels()
        await editor.reload()
        let stage = try await Stage(
            ModelsScreen(session: demo.session, name: "acme", editor: editor),
            of: demo.session, .dark)
        let said = try await stage.heard().map(\.label)
        let failure = try #require(said.firstIndex(of: "Your Mac didn't answer."))
        let save = try #require(said.firstIndex(of: "Save"))
        #expect(failure < save)
        #expect(!editor.saveFailed)
    }

    @Test func uncertainSaveRetainsCommandAndOneReloadAfterUnsupportedRead() async throws {
        for setting in Setting.drawn {
            let link = StagedLink(answers: [.channelPreview: preview(":model codex gpt-6.1-sol")], isWriting: false)
            let demo = try await Demo(link: link)
            let editor = demo.store.editModels()
            let stage = try await Stage(
                ModelsScreen(session: demo.session, name: "acme", editor: editor),
                of: demo.session, setting)
            editor.choose(.claude)
            editor.chooseModel("sonnet")
            link.answer(.channelPreview, preview(nil))
            link.refuse(.channelPost, "Save wasn't confirmed. Reload the setting before trying again.")
            await editor.save()
            await editor.reload()
            let heard = try await stage.heard()
            let said = heard.map(\.label)
            let command = try #require(said.firstIndex(of: ":model claude sonnet"))
            let unsupported = try #require(said.firstIndex { $0.contains("Update Pixelbots on your Mac") })
            let save = try #require(said.firstIndex(of: "Save"))
            let warning = try #require(said.firstIndex { $0.contains("wasn't confirmed") })
            #expect(command < unsupported && unsupported < save && save < warning)
            #expect(!said.contains("Try again"))
            #expect(said.filter { $0 == "Reload setting" }.count == 1)
            #expect(!heard.contains { $0.role == "AXMenuButton" })
            try stage.picture().keep("models-uncertain-\(setting.name)")
        }
    }

    @Test func wholeCustomCommandAndUnavailableReason() async throws {
        let command = ":model codex gpt-acme-long-context-for-checkout-and-mobile-till"
        let link = StagedLink(answers: [.channelPreview: preview(command)], isWriting: false)
        let demo = try await Demo(link: link)
        for setting in Setting.drawn {
            let editor = demo.store.editModels()
            await editor.reload()
            let stage = try await Stage(
                ModelsScreen(session: demo.session, name: "acme", editor: editor),
                of: demo.session, setting)
            let heard = try await stage.heard()
            let said = heard.map(\.label)
            #expect(said.contains(command))
            // AppKit's menu keeps its label to itself (Stage.heard).
            #expect(heard.filter { $0.role == "AXMenuButton" }.count == 2)
            try stage.picture().keep("models-custom-\(setting.name)")
        }
        // A separate page presentation gets a fresh draft, never a queued write.
        link.answer(.channelPreview, preview(nil))
        let unsupported = demo.store.editModels()
        await unsupported.reload()
        let stage = try await Stage(
            ModelsScreen(session: demo.session, name: "acme", editor: unsupported),
            of: demo.session, .dark)
        let said = try await stage.heard().map(\.label)
        #expect(said.contains { $0.contains("Update Pixelbots on your Mac") })
        #expect(!said.contains(command))
    }
}
