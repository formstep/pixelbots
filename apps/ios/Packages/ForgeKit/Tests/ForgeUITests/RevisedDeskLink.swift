#if os(macOS)
import ForgeLink
import ForgeWire
import Foundation
import Synchronization

final class RevisedDeskLink: DeskLink {
    private let demo = FinishedDeskLink()
    private let lead: String
    private let projects: Int
    private let fullResults: Bool
    private let requestedLimit = Mutex<Int?>(nil)
    var resultLimit: Int? { requestedLimit.withLock { $0 } }

    init(lead: String = "lead", projects: Int = 0, fullResults: Bool = false) {
        (self.lead, self.projects, self.fullResults) = (lead, projects, fullResults)
    }
    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    func connect() { demo.connect() }
    func close() { demo.close() }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        var answer = try await demo.call(method, params)
        if method == .projectList, projects > 0,
            var list = try JSONSerialization.jsonObject(with: answer) as? [[String: Any]],
            let first = list.first
        {
            for number in 1...projects {
                var project = first
                project["name"] = "made-up-\(number)"
                project["bots"] = [] as [String]
                project["main"] = false
                list.append(project)
            }
            answer = try JSONSerialization.data(withJSONObject: list)
        }
        if lead != "lead", let text = String(data: answer, encoding: .utf8) {
            answer = Data(text.replacingOccurrences(of: "\"lead\"", with: "\"\(lead)\"").utf8)
        }
        return answer
    }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        let answer = try await demo.call(method, params)
        if method == .resultList {
            let asked = try Wire.decode(ResultsParams.self, from: params)
            requestedLimit.withLock { $0 = asked.limit }
            if fullResults,
                var results = try JSONSerialization.jsonObject(with: answer) as? [[String: Any]],
                let first = results.first
            {
                for number in results.count..<ResultsParams.maximum {
                    var result = first
                    result["card"] = 10_000 + number
                    result["project"] = "another-project"
                    results.append(result)
                }
                return try JSONSerialization.data(withJSONObject: results)
            }
        }
        return answer
    }
}
#endif
