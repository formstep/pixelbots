import ForgeDemo
import ForgeLink
import ForgeWire
import Foundation
import Synchronization

/// A local made-up Mac with exact, replaceable asks and counted answers.
final class QuestionLink: DeskLink {
    private let demo = DemoLink()
    private let list: Mutex<String>
    private let given = Mutex<[String]>([])
    private let refusal = Mutex<String?>(nil)
    private let held = Mutex(false)
    private let history = Mutex<String?>(nil)
    private let runs = Mutex<String?>(nil)
    private let stopped = Mutex<[Int]>([])
    var cancellations: [Int] { stopped.withLock { $0 } }
    func showRuns(_ json: String) { runs.withLock { $0 = json } }
    func showHistory(_ json: String) { history.withLock { $0 = json } }
    func hold(_ value: Bool) { held.withLock { $0 = value } }

    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }

    init(_ json: String) { list = Mutex(json) }
    func connect() { demo.connect() }
    func close() { demo.close() }
    func replace(_ json: String) { list.withLock { $0 = json } }
    func refuse(_ words: String) { refusal.withLock { $0 = words } }
    var answers: [String] { given.withLock { $0 } }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        if method == .approvalList { return list.withLock { Data($0.utf8) } }
        if method == .channelHistory, let json = history.withLock({ $0 }) { return Data(json.utf8) }
        if method == .runList, let json = runs.withLock({ $0 }) { return Data(json.utf8) }
        if method == .runCancel, let json = runs.withLock({ $0 }) {
            let params = try Wire.decode(RunParams.self, from: params)
            stopped.withLock { $0.append(params.run) }
            let values = try JSONSerialization.jsonObject(with: Data(json.utf8)) as? [[String: Any]]
            let found = values?.first { ($0["number"] as? Int) == params.run } ?? [:]
            return try JSONSerialization.data(withJSONObject: found)
        }
        if method == .approvalResolve || method == .questionAnswer {
            given.withLock { $0.append(String(decoding: params, as: UTF8.self)) }
            while held.withLock({ $0 }) { try await Task.sleep(for: .milliseconds(1)) }
            if let words = refusal.withLock({ $0 }) {
                throw LinkError.refused(RpcError(code: RpcError.conflict, message: words))
            }
            replace("[]")
            return Data("{}".utf8)
        }
        return try await demo.call(method, params)
    }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        try await demo.call(method, params)
    }
}
