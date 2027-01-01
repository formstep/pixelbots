import ForgeDemo
import ForgeLink
import ForgeWire
import Foundation
import Synchronization

/// Authoritative history changes on resolution, as forged's does. The notice
/// words deliberately do not change; only its structured ending does.
final class NoticeJourneyLink: DeskLink {
    private let demo = DemoLink()
    private let answer = Mutex<String?>(nil)
    private let events: AsyncStream<Note>.Continuation
    let notes: AsyncStream<Note>
    let channel: String
    var states: AsyncStream<LinkState> { demo.states }
    var answerMeans: AnswerMeans { .unsigned }
    init(channel: String) {
        self.channel = channel
        (notes, events) = AsyncStream.makeStream()
        Task { [events, demo] in
            for await note in demo.notes { events.yield(note) }
        }
    }
    func connect() { demo.connect() }
    func close() { demo.close() }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        switch method {
        case .approvalList:
            return Data((answer.withLock { $0 } == nil ? """
            [{"id":7,"requested_by":"backend-developer","channel":"\(channel)","created_at_ms":1,
              "ask":{"kind":"mention","bot":"backend-developer","channel":"\(channel)","run":151,"text":"Original words: @you look at this."}}]
            """ : "[]").utf8)
        case .channelHistory:
            let ending = answer.withLock { $0 }.map { ",\"ended\":{\"kind\":\"mention\",\"command\":false,\"how\":{\"answered\":{\"answer\":\"\($0)\",\"edited\":false}}}" } ?? ""
            return Data("""
            [{"seq":1,"id":"original","channel":"\(channel)","author":"backend-developer","author_kind":"bot","text":"Original words: @you look at this.","ts_ms":1},
             {"seq":2,"id":"notice","channel":"\(channel)","author":"forge","author_kind":"forge","text":"developer mentioned you","ts_ms":1,
              "approval":{"asks":{"id":7,"what":"developer mentioned you"}}\(ending)}]
            """.utf8)
        case .approvalResolve:
            let json = try JSONSerialization.jsonObject(with: params) as? [String: Any]
            answer.withLock { $0 = json?["answer"] as? String }
            events.yield(.event(EventRecord(seq: 901, factory: "acme", kind: "approval.resolved", subject: "approval:7")))
            return Data("{}".utf8)
        case .runList: return Data("[]".utf8)
        default: return try await demo.call(method, params)
        }
    }
    func call(_ method: DeskMethod, _ params: Data) async throws -> Data { try await demo.call(method, params) }
}
