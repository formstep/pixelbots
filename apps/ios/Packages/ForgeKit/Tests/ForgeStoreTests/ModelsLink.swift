import ForgeLink
import ForgeWire
import Foundation
import Synchronization
import Testing

/// Snapshots each reply on entry; numbered gates let tests complete calls in
/// either order without depending on task scheduling or cancellation.
final class ModelsLink: Link {
    let states = AsyncStream<LinkState> { $0.finish() }
    let notes = AsyncStream<Note> { $0.finish() }
    let canSend = true
    struct State {
        var note: String? = ":model codex gpt-acme-long-context"
        var posts: [String] = []
        var factories: [String] = []
        var requests: [String] = []
        var planned = false
        var postRuns = false
        var fail = false
        var applies = true
        var refusedCalls: Set<Int> = []
        var gates: Set<Int> = []
        var waiting: [Int: CheckedContinuation<Void, Never>] = [:]
    }
    private let state = Mutex(State())
    var note: String? { get { state.withLock(\.note) } set { state.withLock { $0.note = newValue } } }
    var planned: Bool { get { state.withLock(\.planned) } set { state.withLock { $0.planned = newValue } } }
    var postRuns: Bool { get { state.withLock(\.postRuns) } set { state.withLock { $0.postRuns = newValue } } }
    var fail: Bool { get { state.withLock(\.fail) } set { state.withLock { $0.fail = newValue } } }
    var applies: Bool { get { state.withLock(\.applies) } set { state.withLock { $0.applies = newValue } } }
    var posts: [String] { state.withLock(\.posts) }
    var requests: [String] { state.withLock(\.requests) }
    var factories: [String] { state.withLock(\.factories) }
    func refuse(_ call: Int) { state.withLock { _ = $0.refusedCalls.insert(call) } }
    func hold(_ call: Int) { state.withLock { _ = $0.gates.insert(call) } }
    func waiting(_ call: Int) -> Bool { state.withLock { $0.waiting[call] != nil } }
    func release(_ call: Int) {
        state.withLock { $0.waiting.removeValue(forKey: call) }?.resume()
    }
    func connect() {}
    func close() {}
    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        let params = try Wire.decode(PostParams.self, from: params)
        #expect(params.channel == "all")
        let (snapshot, call) = state.withLock { state in
            state.factories.append(params.factory)
            if method == .channelPost {
                state.posts.append(params.text)
                if let request = params.requestId { state.requests.append(request) }
                if !state.fail && state.applies && !state.refusedCalls.contains(state.factories.count) {
                    state.note = params.text
                }
            }
            return (state, state.factories.count)
        }
        if snapshot.gates.contains(call) {
            await withCheckedContinuation { continuation in
                state.withLock { $0.waiting[call] = continuation }
            }
        }
        if snapshot.refusedCalls.contains(call) {
            throw LinkError.refused(RpcError(code: RpcError.invalidFactory, message: "Factory unavailable."))
        }
        if method == .channelPost && snapshot.fail { throw LinkError.noAnswer }
        let json: String
        if method == .channelPreview {
            #expect(params.text == ":model")
            #expect(params.requestId == nil)
            let note = try snapshot.note.map { String(decoding: try Wire.encode($0), as: UTF8.self) } ?? "null"
            json = "{\"mentioned\":false,\"channel\":\"all\",\"runs\":\(snapshot.planned ? "[{\"bot\":\"lead\"}]" : "[]"),\"note\":\(note),\"unknown_mentions\":[]}"
        } else {
            #expect(params.requestId != nil)
            let run = """
                {"number":1,"id":"run-1","bot":"lead","channel":"all","status":"queued",
                 "standing":"queued","created_at_ms":0,"updated_at_ms":0}
                """
            json = """
                {"message":{"seq":1,"id":"m1","channel":"all","ts_ms":0,
                 "author":"you","author_kind":"you","text":"saved"},
                 "runs":[\(snapshot.postRuns ? run : "")]}
                """
            // A malformed reply would bypass the store's check for unexpected runs.
            if snapshot.postRuns {
                let result = try? Wire.decode(PostResult.self, from: Data(json.utf8))
                #expect(result?.runs.map(\.id) == ["run-1"])
            }
        }
        return Data(json.utf8)
    }
}
