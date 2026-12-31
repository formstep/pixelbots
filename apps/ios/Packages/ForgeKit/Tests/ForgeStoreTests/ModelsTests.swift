import ForgeLink
import ForgeWire
import Foundation
import Testing
@testable import ForgeStore

@MainActor struct ModelsTests {
    private func until(_ condition: () -> Bool) async throws {
        for _ in 0..<2_000 where !condition() { try await Task.sleep(for: .milliseconds(1)) }
        try #require(condition())
    }

    @Test func strictNotes() {
        for bad in [nil, "", ":model", ":model default ", ":model codex a b", ":model claude a\n", ":model other opus", ":model codex ", ":model  sonnet", ":model Codex gpt-6.1-sol", ":model default sonnet", ":model claude sonnet\u{0}"] as [String?] {
            #expect(ModelSetting(note: bad) == nil)
        }
        #expect(ModelSetting(note: ":model default") == .defaults)
        #expect(ModelSetting(note: ":model codex gpt-acme-long-context") == .selected(.codex, "gpt-acme-long-context"))
        #expect(ModelSetting(note: ":model claude claude-acme_custom.1") == .selected(.claude, "claude-acme_custom.1"))
        #expect(ModelSetting(note: ":model claude claude-") == .selected(.claude, "claude-"))
        for provider in ["codex", "claude"] {
            let prefix = provider == "codex" ? "gpt-" : "claude-"
            let boundary = prefix + String(repeating: "x", count: 80 - prefix.utf8.count)
            #expect(ModelSetting(note: ":model \(provider) \(boundary)") != nil)
            #expect(ModelSetting(note: ":model \(provider) \(boundary)x") == nil)
        }
    }

    @Test(arguments: [
        ":model codex sonnet", ":model claude gpt-6.1-sol", ":model claude acme-custom",
        ":model codex gpt-", ":model other opus", ":model codex gpt-x/y",
        ":model claude claude-é", ":model codex gpt-💡", ":model claude claude-x;",
        ":model codex gpt-x\t", ":model codex gpt-x --help",
        ":model codex gpt-" + String(repeating: "x", count: 77),
        ":model claude claude-" + String(repeating: "x", count: 74)
    ])
    func malformedPreviewNeverEnablesWrites(note: String) async {
        #expect(ModelSetting(note: note) == nil)
        let link = ModelsLink()
        link.note = note
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        #expect(store.unsupported)
        #expect(!store.canEdit)
        #expect(!store.canSave)
        store.choose(.claude)
        store.restoreDefaults()
        await store.save()
        #expect(store.draft == nil)
        #expect(link.posts.isEmpty)
    }

    @Test func aClickSetsAModelAtOnce() async {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        await store.choose(.selected(.claude, "haiku"))
        #expect(store.current == .selected(.claude, "haiku") && link.posts.count == 1)
        await store.choose(.selected(.claude, "haiku"))
        #expect(link.posts.count == 1, "it's set already")
        // One that isn't its provider's is no choice.
        await store.choose(.selected(.claude, "gpt-6.1-sol"))
        #expect(link.posts.count == 1)
        await store.choose(.defaults)
        #expect(store.current == .defaults)
    }

    @Test func aModelOfYourOwnStaysAmongThoseToChooseFrom() async {
        let link = ModelsLink()
        link.note = ":model claude claude-own-1"
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        #expect(store.models(of: .claude).last == "claude-own-1")
        #expect(store.models(of: .codex) == ModelSetting.Provider.codex.models)
    }

    @Test(arguments: [2, 3])
    func refusedPostDiffersFromRefusedConfirmation(call: Int) async {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        let original = store.current
        store.choose(.claude)
        link.refuse(call)
        await store.save()
        #expect(store.failure == (call == 2
            ? "Factory unavailable."
            : "Save wasn't confirmed. Reload the setting before trying again."))
        #expect(store.saveFailed)
        #expect(!store.confirmed)
        #expect(!store.canEdit)
        #expect(!store.canSave)
        #expect(store.draft == .selected(.claude, "opus"))
        #expect(store.current == original)
        await store.save()
        #expect(link.posts == [":model claude opus"])
        #expect(link.factories.count == call)
        await store.reload()
        #expect(!store.saveFailed)
        #expect(!store.confirmed)
        #expect(store.canSave == (call == 2))
        #expect(store.current == (call == 2 ? original : store.draft))
        #expect(link.posts == [":model claude opus"])
    }

    @Test func choicesNeverWriteAndSaveConfirmsBothDirections() async {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        #expect(store.draft == .selected(.codex, "gpt-acme-long-context"))
        store.choose(.claude)
        #expect(store.draft?.command == ":model claude opus")
        store.chooseModel("haiku")
        #expect(link.posts.isEmpty)
        await store.save()
        #expect(store.confirmed)
        #expect(link.posts == [":model claude haiku"])
        store.choose(.codex)
        store.chooseModel("gpt-6.3-astra")
        await store.save()
        #expect(store.confirmed)
        store.restoreDefaults()
        #expect(link.posts.count == 2)
        await store.save()
        #expect(store.current == .defaults)
        #expect(link.posts == [":model claude haiku", ":model codex gpt-6.3-astra", ":model default"])
        #expect(Set(link.requests).count == 3)
        #expect(link.factories.allSatisfy { $0 == "acme" })
    }

    @Test func cancellingChangedDraftNeverPostsAndReopeningReadsAgain() async {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        store.choose(.claude)
        store.close()
        await store.save()
        let fresh = ModelsStore(factory: "acme", link: link, connected: true)
        await fresh.reload()
        #expect(fresh.draft == fresh.current)
        #expect(fresh.draft != store.draft)
        #expect(link.posts.isEmpty)
    }

    @Test func unsupportedAndFailedWriteRequireReadOnlyReload() async {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        link.note = nil
        await store.reload()
        #expect(store.unsupported)
        await store.save()
        #expect(link.posts.isEmpty)
        link.note = ":model default"
        link.planned = true
        await store.reload()
        #expect(!store.canEdit)
        link.planned = false
        await store.reload()
        store.choose(.claude)
        link.fail = true
        await store.save()
        #expect(store.failure != nil)
        #expect(store.saveFailed)
        #expect(!store.canSave)
        #expect(store.draft == .selected(.claude, "opus"))
        await store.save()
        #expect(link.posts.count == 1)
        link.fail = false
        await store.reload()
        #expect(link.posts.count == 1)
        #expect(store.canSave)
    }

    @Test(arguments: [false, true])
    func delayedPreviewCannotReviveAClosedOrDisconnectedEditor(close: Bool) async throws {
        let link = ModelsLink()
        link.hold(1)
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        let read = Task { await store.reload() }
        try await until { link.waiting(1) }
        if close { store.close() } else { store.connection(false) }
        link.release(1)
        await read.value
        #expect(store.current == nil)
        #expect(!store.canEdit)
    }

    @Test func newestPreviewWinsInReverseCompletionOrder() async throws {
        let link = ModelsLink()
        link.hold(1)
        let store = ModelsStore(factory: "notes-app", link: link, connected: true)
        let old = Task { await store.reload() }
        try await until { link.waiting(1) }
        link.note = ":model claude sonnet"
        await store.reload()
        #expect(store.current == .selected(.claude, "sonnet"))
        #expect(link.waiting(1), "old preview is still pending after new preview completes")
        link.release(1)
        await old.value
        #expect(store.current == .selected(.claude, "sonnet"))
        #expect(store.draft == store.current)
        #expect(link.factories == ["notes-app", "notes-app"])
        #expect(link.posts.isEmpty)
    }

    @Test func repeatedSaveWhileWaitingPostsOnlyOnce() async throws {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        store.choose(.claude)
        link.hold(2)
        let save = Task { await store.save() }
        try await until { link.waiting(2) }
        await store.save()
        store.choose(.codex)
        #expect(store.draft == .selected(.claude, "opus"))
        link.release(2)
        await save.value
        #expect(link.posts.count == 1)
        #expect(store.confirmed)
    }

    @Test(arguments: [false, true])
    func reconnectRefreshesUntouchedDraftButKeepsRealEdits(edited: Bool) async throws {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        if edited { store.restoreDefaults() }
        store.connection(false)
        link.note = ":model claude sonnet"
        store.connection(true)
        try await until { store.canEdit }
        #expect(store.current == .selected(.claude, "sonnet"))
        #expect(store.draft == (edited ? .defaults : store.current))
        #expect(store.canSave == edited)
        #expect(link.posts.isEmpty)
    }

    @Test(arguments: [2, 3], [false, true])
    func delayedWriteAndConfirmationAfterDisconnectOrClosure(call: Int, close: Bool) async throws {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        store.choose(.claude)
        link.hold(call)
        let save = Task { await store.save() }
        try await until { link.waiting(call) }
        if close { store.close() } else { store.connection(false) }
        #expect(!store.canSave)
        #expect(!store.confirmed)
        #expect(store.draft == .selected(.claude, "opus"))
        if !close {
            #expect(store.saveFailed)
            #expect(store.failure?.contains("wasn't confirmed") == true)
            // An unsupported reconnect cannot resolve an uncertain outcome.
            link.note = nil
            store.connection(true)
            try await until { store.unsupported }
            #expect(store.saveFailed)
            #expect(store.draft == .selected(.claude, "opus"))
        }
        link.release(call)
        await save.value
        #expect(!store.confirmed)
        #expect(link.posts.count == 1)
        if !close {
            link.note = ":model claude opus"
            await store.reload()
            #expect(!store.saveFailed)
            #expect(store.current == store.draft)
            #expect(!store.canSave)
            #expect(!store.confirmed, "a manual reload does not dismiss the editor")
        }
    }

    @Test func replacingEditorIgnoresOldPostAndConfirmation() async throws {
        for call in [2, 3] {
            let link = ModelsLink()
            let factory = FactoryStore(id: "acme", link: link, clock: .phone)
            factory.isConnected = true
            let old = factory.editModels()
            await old.reload()
            old.choose(.claude)
            link.hold(call)
            let save = Task { await old.save() }
            try await until { link.waiting(call) }
            let fresh = factory.editModels()
            link.note = ":model codex gpt-6.1-terra"
            await fresh.reload()
            link.release(call)
            await save.value
            #expect(!old.confirmed)
            #expect(fresh.current == .selected(.codex, "gpt-6.1-terra"))
            #expect(fresh.current == fresh.draft)
            #expect(link.posts.count == 1)
        }
    }

    @Test func unsupportedConfirmationKeepsUnconfirmedDraftUntilSupportedReload() async {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        store.choose(.claude)
        link.planned = true
        await store.save()
        #expect(store.unsupported)
        #expect(store.saveFailed)
        #expect(!store.canEdit)
        #expect(store.draft == .selected(.claude, "opus"))
        await store.reload()
        #expect(store.saveFailed)
        link.planned = false
        await store.reload()
        #expect(!store.saveFailed)
        #expect(!store.canSave)
        #expect(link.posts.count == 1)
    }

    @Test func aMismatchedConfirmationRequiresReload() async {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        store.choose(.claude)
        link.applies = false
        await store.save()
        #expect(link.factories.count == 3, "read, write and confirmation")
        #expect(store.saveFailed)
        #expect(!store.confirmed)
        #expect(!store.canSave)
        #expect(store.draft == .selected(.claude, "opus"))
        await store.save()
        #expect(link.posts.count == 1)
        await store.reload()
        #expect(store.canSave)
        #expect(link.posts.count == 1)
    }

    @Test func unexpectedRunsStopConfirmationEvenWhenTheSettingApplied() async {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        store.choose(.claude)
        link.postRuns = true
        await store.save()
        #expect(link.note == ":model claude opus")
        #expect(link.factories.count == 2, "initial read and write only")
        #expect(store.saveFailed)
        #expect(!store.confirmed)
        #expect(!store.canSave)
        #expect(store.draft == .selected(.claude, "opus"))
        await store.save()
        #expect(link.posts.count == 1)
        await store.reload()
        #expect(!store.saveFailed)
        #expect(!store.canSave)
        #expect(link.posts.count == 1)
    }
}
