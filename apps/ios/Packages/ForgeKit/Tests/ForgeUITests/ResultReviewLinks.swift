import ForgeDemo
import ForgeLink
import ForgeWire
import Foundation
import Synchronization

/// Accepted results, each from a run that had read something from outside, or
/// none of them.
final class OutsideResultsLink: DeskLink {
    private let finished = FinishedDeskLink()
    private let isOutside: Bool
    var states: AsyncStream<LinkState> { finished.states }
    var notes: AsyncStream<Note> { finished.notes }
    init(isOutside: Bool) { self.isOutside = isOutside }
    func connect() { finished.connect() }
    func close() { finished.close() }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        let bytes = try await finished.call(method, params)
        guard method == .resultList else { return bytes }
        let marked = { (rows: Any?) in
            (rows as? [[String: Any]] ?? []).map { $0.merging(["tainted": self.isOutside]) { $1 } }
        }
        let given = try JSONSerialization.jsonObject(with: bytes)
        guard var page = given as? [String: Any] else { return try JSONSerialization.data(withJSONObject: marked(given)) }
        page["results"] = marked(page["results"])
        return try JSONSerialization.data(withJSONObject: page)
    }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data { try await finished.call(method, params) }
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
