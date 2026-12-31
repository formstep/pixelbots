#if os(macOS)
import ForgeLink
import ForgeWire
import Foundation

final class RevisedDeskLink: DeskLink {
    private let demo = FinishedDeskLink()
    private let lead: String
    private let projects: Int

    init(lead: String = "lead", projects: Int = 0) { (self.lead, self.projects) = (lead, projects) }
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

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data { try await demo.call(method, params) }
}
#endif
