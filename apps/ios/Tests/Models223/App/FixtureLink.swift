import ForgeDemo
import ForgeLink
import ForgeWire
import Foundation
import Synchronization

/// Entirely local: no phone bridge, keys, relay, daemon, or persisted settings.
final class FixtureLink: ForgeLink.Link {
    private let demo = DemoLink()
    let states: AsyncStream<LinkState>
    private let stateStream: AsyncStream<LinkState>.Continuation
    private let setting = Mutex(":model codex gpt-6.1-sol")
    private let degraded = Mutex(false)
    private let posted = Mutex(false)
    private let state = ProcessInfo.processInfo.environment["STATE"] ?? "normal"

    init() {
        (states, stateStream) = AsyncStream.makeStream()
        let stream = demo.states
        let sink = stateStream
        Task { for await value in stream { sink.yield(value) } }
    }

    var notes: AsyncStream<Note> { demo.notes }
    func connect() { demo.connect() }
    func close() { demo.close() }

    func call<P: Encodable & Sendable, R: Decodable & Sendable>(
        _ method: ForgeWire.Method, _ params: P
    ) async throws -> R {
        if method == .factoryList && degraded.withLock({ $0 }) {
            return try decode("""
                [{"id":"acme","name":"acme","state":"degraded","problem":"Invalid bot configuration"}]
                """)
        }
        if method == .channelPreview || method == .channelPost {
            let params = try Wire.decode(PostParams.self, from: Wire.encode(params))
            if params.text.hasPrefix(":model") {
                if state == "degraded" && !degraded.withLock({ $0 }) {
                    degraded.withLock { $0 = true }
                    Task {
                        try? await Task.sleep(for: .milliseconds(300))
                        stateStream.yield(.open(Hello(mac: "studio-mac")))
                    }
                }
                if method == .channelPost {
                    posted.withLock { $0 = true }
                    if state == "failed" { throw LinkError.noAnswer }
                    setting.withLock { $0 = params.text }
                    return try decode("""
                        {"message":{"seq":1,"id":"m","channel":"all","ts_ms":0,"author":"you","author_kind":"you","text":"saved"},"runs":[]}
                        """)
                }
                let note = state == "uncertain" && posted.withLock({ $0 })
                    ? "null" : "\"\(setting.withLock { $0 })\""
                return try decode("""
                    {"mentioned":false,"channel":"all","runs":[],"unknown_mentions":[],"note":\(note)}
                    """)
            }
        }
        return try await demo.call(method, params)
    }

    private func decode<R: Decodable>(_ json: String) throws -> R {
        try Wire.decode(R.self, from: Data(json.utf8))
    }
}
