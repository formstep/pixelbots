import ForgeWire
import Foundation

/// The bots you deleted in a made-up factory, and its answers without them.
struct DemoGone {
    private var faces: [String: Face] = [:]

    mutating func add(_ bot: BotInfo) { faces[bot.id] = bot.face }

    /// An answer as it is once they're gone: not on the list of bots, in no
    /// project, and on no open card.
    func without(_ answer: Data, to method: ForgeWire.Method) throws -> Data {
        guard !faces.isEmpty else { return answer }
        let value = try JSONSerialization.jsonObject(with: answer)
        let changed: Any
        switch method {
        case .botList:
            changed = (value as? [[String: Any]] ?? []).filter { !isGone($0) }
        case .projectList:
            changed = (value as? [[String: Any]] ?? []).map { project in
                var project = project
                project["bots"] = (project["bots"] as? [String] ?? []).filter { !isGone($0) }
                return project
            }
        case .boardShow:
            var board = value as? [String: Any] ?? [:]
            board["cards"] = (board["cards"] as? [[String: Any]] ?? []).map(withoutAssignee)
            changed = board
        case .cardShow:
            var detail = value as? [String: Any] ?? [:]
            if let card = detail["card"] as? [String: Any] { detail["card"] = withoutAssignee(card) }
            changed = detail
        default: return answer
        }
        return try JSONSerialization.data(withJSONObject: changed)
    }

    private func withoutAssignee(_ card: [String: Any]) -> [String: Any] {
        var card = card
        if let assignee = card["assignee"] as? [String: Any],
            let bot = assignee["bot"] as? String, faces[bot] != nil,
            card["column"] as? String != "done"
        {
            card["assignee"] = NSNull()
        }
        return card
    }

    /// A bot of the list, or its name among a project's.
    private func isGone(_ value: Any) -> Bool {
        let id = value as? String ?? (value as? [String: Any])?["id"] as? String
        return id.map { faces[$0] != nil } ?? false
    }

    /// The list of factories, each with the bots that are gone from it.
    static func named(_ gone: [String: DemoGone], in list: Data) throws -> Data {
        let factories = try JSONSerialization.jsonObject(with: list) as? [[String: Any]] ?? []
        let named = factories.map { factory in
            let its = (factory["id"] as? String).flatMap { gone[$0] }?.faces ?? [:]
            let deleted = its.map { id, face in
                ["id": id, "face": ["shape": Int(face.shape), "hue": Int(face.hue)]] as [String: Any]
            }
            return deleted.isEmpty ? factory : factory.merging(["deleted_bots": deleted]) { $1 }
        }
        return try JSONSerialization.data(withJSONObject: named)
    }
}
