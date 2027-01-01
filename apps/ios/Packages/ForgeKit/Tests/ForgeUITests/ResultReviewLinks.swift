import ForgeDemo
import ForgeLink
import ForgeWire
import Foundation
import Synchronization

/// A pre-50 Mac project reply: pending previews were included in its total.
/// This deliberately mixed page keeps the UI's acceptance guard testable.
final class MixedResultPageLink: DeskLink {
    private let demo = DemoLink()
    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    func connect() { demo.connect() }
    func close() { demo.close() }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        if method == .resultList, try Wire.decode(ResultsParams.self, from: params).project != nil {
            let bytes = try await demo.call(method, Wire.encode(ResultsParams(factory: "acme", limit: 200)))
            let rows = try JSONSerialization.jsonObject(with: bytes) as! [[String: Any]]
            let pending = rows.first { $0["card"] as? Int == 80 }!
            let finished = rows.first { $0["card"] as? Int == 97 }!
            let accepted = (101...104).map { number in
                var row = finished
                row["card"] = number
                return row
            }
            return try JSONSerialization.data(withJSONObject: ["results": [pending] + accepted, "total": 5])
        }
        let bytes = try await demo.call(method, params)
        if method == .boardShow {
            var board = try JSONSerialization.jsonObject(with: bytes) as! [String: Any]
            let cards = board["cards"] as! [[String: Any]]
            guard let done = cards.first(where: { $0["number"] as? Int == 97 }) else { return bytes }
            board["cards"] = cards + (101...104).map { number in
                var card = done
                card["number"] = number
                card["column"] = "done"
                card["standing"] = NSNull()
                return card
            }
            return try JSONSerialization.data(withJSONObject: board)
        }
        return bytes
    }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data { try await demo.call(method, params) }
}

/// Only a real approval.resolve once changes the board to accepted work.
final class ResultAnswerLink: DeskLink {
    private let demo = DemoLink()
    private let finished = FinishedDeskLink()
    private let answer = Mutex<DeskAnswerParams.Answer?>(nil)
    private let given = Mutex<[DeskAnswerParams]>([])
    var answers: [DeskAnswerParams] { given.withLock { $0 } }
    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    func connect() { demo.connect() }
    func close() { demo.close() }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        if method == .approvalResolve {
            let taken = try Wire.decode(DeskAnswerParams.self, from: params)
            given.withLock { $0.append(taken) }
            answer.withLock { $0 = taken.answer }
            return Data("{}".utf8)
        }
        if method == .approvalList {
            if answer.withLock({ $0 != nil }) { return Data("[]".utf8) }
            let bytes = try await demo.call(method, params)
            let asks = try JSONSerialization.jsonObject(with: bytes) as! [[String: Any]]
            return try JSONSerialization.data(withJSONObject: asks.filter {
                let ask = $0["ask"] as? [String: Any]
                return ask?["kind"] as? String == "done" && ask?["card"] as? Int == 80
            })
        }
        if answer.withLock({ $0 == .once }) { return try await finished.call(method, params) }
        return try await demo.call(method, params)
    }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data { try await demo.call(method, params) }
}

/// A full newest window without #80, which lives in an already-loaded older page.
final class OlderResultLink: DeskLink {
    static let cursor = ResultCursor(atMs: 1_798_106_400_000, card: 97)
    private let demo = FinishedDeskLink()
    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    func connect() { demo.connect() }
    func close() { demo.close() }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        let bytes = try await demo.call(method, params)
        if method == .resultList {
            let asked = try Wire.decode(ResultsParams.self, from: params)
            if asked.project == nil {
                let rows = try JSONSerialization.jsonObject(with: bytes) as! [[String: Any]]
                let sample = rows.first { $0["card"] as? Int == 97 }!
                return try JSONSerialization.data(withJSONObject: (1_000..<1_200).map { number in
                    var row = sample
                    row["card"] = number
                    return row
                })
            }
        }
        return bytes
    }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data { try await demo.call(method, params) }
}
