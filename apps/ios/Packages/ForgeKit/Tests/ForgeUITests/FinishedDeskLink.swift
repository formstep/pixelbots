#if os(macOS)
import ForgeDemo
import ForgeLink
import ForgeWire
import Foundation

/// The made-up factory after the person accepted its two pictured results.
/// The iPhone fixtures retain their original unanswered Done question.
final class FinishedDeskLink: DeskLink {
    private let demo = DemoLink(hasPast: true)
    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    func connect() { demo.connect() }
    func close() { demo.close() }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        if method == .resultList, let asked = try? Wire.decode(ResultsParams.self, from: params), let project = asked.project {
            let legacy = ResultsParams(factory: asked.factory, limit: ResultsParams.maximum)
            let bytes = try await demo.call(method, Wire.encode(legacy))
            let all = (try JSONSerialization.jsonObject(with: bytes) as? [[String: Any]] ?? [])
                .filter { $0["project"] as? String == project }
            let rows = all.filter { row in
                guard let before = asked.before else { return true }
                return (row["at_ms"] as? Int ?? 0, row["card"] as? Int ?? 0) < (before.atMs, before.card)
            }
            return try JSONSerialization.data(withJSONObject: ["results": rows, "total": all.count])
        }
        let answer = try await demo.call(method, params)
        if method == .approvalList,
            let asks = try JSONSerialization.jsonObject(with: answer) as? [[String: Any]]
        {
            let pending = asks.filter { ask in
                let detail = ask["ask"] as? [String: Any]
                return detail?["kind"] as? String != "done" || detail?["card"] as? Int != 80
            }
            return try JSONSerialization.data(withJSONObject: pending)
        }
        if method == .boardShow,
            var board = try JSONSerialization.jsonObject(with: answer) as? [String: Any],
            let cards = board["cards"] as? [[String: Any]]
        {
            board["cards"] = cards.map { info in
                var card = info
                if [80, 97].contains(card["number"] as? Int ?? 0) {
                    card["column"] = "done"
                    card["standing"] = NSNull()
                }
                return card
            }
            return try JSONSerialization.data(withJSONObject: board)
        }
        if method == .cardShow,
            var detail = try JSONSerialization.jsonObject(with: answer) as? [String: Any],
            var card = detail["card"] as? [String: Any],
            [80, 97].contains(card["number"] as? Int ?? 0)
        {
            card["column"] = "done"
            card["standing"] = NSNull()
            detail["card"] = card
            return try JSONSerialization.data(withJSONObject: detail)
        }
        return answer
    }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        try await demo.call(method, params)
    }
}
#endif
