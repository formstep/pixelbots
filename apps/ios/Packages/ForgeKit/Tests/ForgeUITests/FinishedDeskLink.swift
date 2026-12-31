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
        let answer = try await demo.call(method, params)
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
