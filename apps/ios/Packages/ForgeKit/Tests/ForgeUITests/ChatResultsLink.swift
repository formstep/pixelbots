import ForgeLink
import ForgeWire
import Foundation

/// Accepted work and its durable answer notices in the one lead chat.
/// The fixtures for the still-pending Done question are left untouched.
final class ChatResultsLink: DeskLink {
    private let demo = FinishedDeskLink()
    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    func connect() { demo.connect() }
    func close() { demo.close() }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        let asked = try JSONSerialization.jsonObject(with: params) as? [String: Any] ?? [:]
        if method == .channelHistory, asked["channel"] as? String == "all" {
            return Data(Self.chat.utf8)
        }
        if method == .approvalList { return Data("[]".utf8) }
        let answer = try await demo.call(method, params)
        if method == .resultList {
            let object = try JSONSerialization.jsonObject(with: answer)
            func accepted(_ row: [String: Any]) -> [String: Any] {
                var row = row
                let card = row["card"] as? Int ?? 0
                if [80, 97].contains(card) { row["done_at_ms"] = 1_798_106_470_000 }
                return row
            }
            if let rows = object as? [[String: Any]] {
                return try JSONSerialization.data(withJSONObject: rows.map(accepted))
            }
            if var page = object as? [String: Any], let rows = page["results"] as? [[String: Any]] {
                page["results"] = rows.map(accepted)
                return try JSONSerialization.data(withJSONObject: page)
            }
        }
        return answer
    }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data { try await demo.call(method, params) }

    private static let chat = #"""
    [
      {"seq":1,"id":"you","channel":"all","author":"you","author_kind":"you","text":"Customers ask for gift cards. Can we do that?","ts_ms":1798106400000},
      {"seq":2,"id":"lead","channel":"all","author":"lead","author_kind":"bot","text":"Yes. I made shop ready for it. @backend-developer starts with #83. The explanation is in refunds-explained.md.","ts_ms":1798106460000},
      {"seq":3,"id":"done80","channel":"all","author":"forge","author_kind":"forge","text":"You said #80 is done.","ts_ms":1798106470000,"approval":{"answers":{"id":80}}},
      {"seq":4,"id":"done97","channel":"all","author":"forge","author_kind":"forge","text":"You said #97 is done.","ts_ms":1798106470000,"approval":{"answers":{"id":97}}}
    ]
    """#
}
