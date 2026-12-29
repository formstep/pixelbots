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

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        if method == .factoryList && degraded.withLock({ $0 }) {
            return Data("""
                [{"id":"acme","name":"acme","state":"degraded","problem":"Invalid bot configuration"}]
                """.utf8)
        }
        if method == .channelPreview || method == .channelPost {
            let params = try Wire.decode(PostParams.self, from: params)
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
                    return Data("""
                        {"message":{"seq":1,"id":"m","channel":"all","ts_ms":0,"author":"you","author_kind":"you","text":"saved"},"runs":[]}
                        """.utf8)
                }
                let note = state == "uncertain" && posted.withLock({ $0 })
                    ? "null" : "\"\(setting.withLock { $0 })\""
                return Data("""
                    {"mentioned":false,"channel":"all","runs":[],"unknown_mentions":[],"note":\(note)}
                    """.utf8)
            }
        }
        return try await demo.call(method, params)
    }
}
