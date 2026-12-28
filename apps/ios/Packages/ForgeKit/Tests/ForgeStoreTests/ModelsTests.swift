import ForgeLink
import ForgeWire
import Foundation
import Synchronization
import Testing
@testable import ForgeStore

@MainActor struct ModelsTests {
    private func until(_ condition: () -> Bool) async throws {
        for _ in 0..<2_000 where !condition() { try await Task.sleep(for: .milliseconds(1)) }
        try #require(condition())
    }

    @Test func strictNotes() {
        for bad in [nil, "", ":model", ":model default ", ":model codex a b", ":model claude a\n", ":model other opus", ":model codex "] as [String?] {
            #expect(ModelSetting(note: bad) == nil)
        }
        #expect(ModelSetting(note: ":model default") == .defaults)
        #expect(ModelSetting(note: ":model codex custom") == .selected(.codex, "custom"))
    }

    @Test func choicesNeverWriteAndSaveConfirmsBothDirections() async {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        #expect(store.draft == .selected(.codex, "custom"))
        store.choose(.claude)
        #expect(store.draft?.command == ":model claude opus")
        #expect(link.posts.isEmpty)
        await store.save()
        #expect(store.confirmed)
        #expect(link.posts == [":model claude opus"])
        store.choose(.codex)
        await store.save()
        #expect(store.confirmed)
        store.restoreDefaults()
        #expect(link.posts.count == 2)
        await store.save()
        #expect(store.current == .defaults)
        #expect(link.posts.last == ":model default")
        #expect(link.factories.allSatisfy { $0 == "acme" })
        store.close()
        #expect(link.posts.count == 3)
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

    @Test func delayedPreviewCannotReviveAClosedOrDisconnectedEditor() async throws {
        for close in [false, true] {
            let link = ModelsLink()
            link.hold = true
            let store = ModelsStore(factory: "acme", link: link, connected: true)
            let read = Task { await store.reload() }
            try await until { store.loading }
            if close { store.close() } else { store.connection(false) }
            link.hold = false
            await read.value
            #expect(store.current == nil)
            #expect(!store.canEdit)
        }
    }

    @Test func newestPreviewWinsAndOtherFactoriesAreNeverUsed() async throws {
        let link = ModelsLink()
        link.hold = true
        let store = ModelsStore(factory: "notes-app", link: link, connected: true)
        let old = Task { await store.reload() }
        try await until { link.factories.count == 1 }
        link.note = ":model claude sonnet"
        link.hold = false
        await store.reload()
        await old.value
        #expect(store.current == .selected(.claude, "sonnet"))
        #expect(link.factories == ["notes-app", "notes-app"])
        #expect(link.posts.isEmpty)
    }

    @Test func repeatedSaveWhileWaitingPostsOnlyOnce() async throws {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        store.choose(.claude)
        link.hold = true
        let save = Task { await store.save() }
        try await until { store.saving }
        await store.save()
        store.choose(.codex)
        #expect(store.draft == .selected(.claude, "opus"))
        link.hold = false
        await save.value
        #expect(link.posts.count == 1)
        #expect(store.confirmed)
    }

    @Test func lostConnectionAndClosedEditorIgnoreDelayedRead() async {
        let link = ModelsLink()
        let store = ModelsStore(factory: "acme", link: link, connected: true)
        await store.reload()
        store.choose(.claude)
        store.connection(false)
        #expect(!store.canSave)
        await store.save()
        #expect(link.posts.isEmpty)
        store.close()
        store.connection(true)
        #expect(!store.canEdit)
    }
}

private final class ModelsLink: Link {
    let states = AsyncStream<LinkState> { $0.finish() }
    let notes = AsyncStream<Note> { $0.finish() }
    struct State {
        var note: String? = ":model codex custom"
        var posts: [String] = []
        var factories: [String] = []
        var planned = false
        var fail = false
        var hold = false
    }
    private let state = Mutex(State())
    var note: String? { get { state.withLock(\.note) } set { state.withLock { $0.note = newValue } } }
    var planned: Bool { get { state.withLock(\.planned) } set { state.withLock { $0.planned = newValue } } }
    var fail: Bool { get { state.withLock(\.fail) } set { state.withLock { $0.fail = newValue } } }
    var hold: Bool { get { state.withLock(\.hold) } set { state.withLock { $0.hold = newValue } } }
    var posts: [String] { state.withLock(\.posts) }
    var factories: [String] { state.withLock(\.factories) }
    func connect() {}
    func close() {}
    func call<P: Encodable & Sendable, R: Decodable & Sendable>(_ method: ForgeWire.Method, _ params: P) async throws -> R {
        let params = try Wire.decode(PostParams.self, from: Wire.encode(params))
        #expect(params.channel == "all")
        let snapshot = state.withLock { state in
            state.factories.append(params.factory)
            if method == .channelPost {
                state.posts.append(params.text)
                if !state.fail { state.note = params.text }
            }
            return state
        }
        while state.withLock(\.hold) { try await Task.sleep(for: .milliseconds(10)) }
        if method == .channelPost && snapshot.fail { throw LinkError.noAnswer }
        let json: String
        if method == .channelPreview {
            #expect(params.text == ":model")
            #expect(params.requestId == nil)
            let note = snapshot.note.map { "\"\($0)\"" } ?? "null"
            json = "{\"mentioned\":false,\"channel\":\"all\",\"runs\":\(snapshot.planned ? "[{\"bot\":\"lead\"}]" : "[]"),\"note\":\(note),\"unknown_mentions\":[]}"
        } else {
            #expect(params.requestId != nil)
            json = "{\"message\":{\"seq\":1,\"id\":\"m1\",\"channel\":\"all\",\"ts_ms\":0,\"author\":\"you\",\"author_kind\":\"you\",\"text\":\"saved\"},\"runs\":[]}"
        }
        return try Wire.decode(R.self, from: Data(json.utf8))
    }
}
