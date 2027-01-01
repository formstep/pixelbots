import ForgeDemo
import ForgeLink
import ForgeWire
import Foundation

/// A completed request whose title is deliberately not its result sentence.
final class RequestTrailLink: DeskLink {
    private let demo = DemoLink(hasPast: true)
    let title: String
    let description: String?

    init(title: String = "Original request", description: String? = nil) {
        self.title = title
        self.description = description
    }

    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    func connect() { demo.connect() }
    func close() { demo.close() }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        let answer = try await demo.call(method, params)
        if method == .cardShow,
           var detail = try JSONSerialization.jsonObject(with: answer) as? [String: Any],
           var card = detail["card"] as? [String: Any], card["number"] as? Int == 80 {
            card["title"] = title
            card["description"] = description ?? ""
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
