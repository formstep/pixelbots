import ForgeLink
import ForgeWire
import Foundation

/// What only the Mac app asks the made-up factory for, from the file
/// `<factory>-desk.json`: its documents, its files, and what its bots
/// remember. A factory without that file has none of it.
struct DemoDesk {
    private let data: Data?

    init(_ data: Data?) { self.data = data }

    private var file: [String: Any] {
        let read = data.flatMap { try? JSONSerialization.jsonObject(with: $0) }
        return read as? [String: Any] ?? [:]
    }

    /// The params that change an answer.
    struct Asked: Decodable {
        var factory: String?
        var id: Int?
        var project: String?
        var name: String?
        var version: Int?
        var bot: String?
        var content: String?
        var server: String?
        var card: Int?
        var side: PictureSide?
        var limit: Int?
        var before: ResultCursor?
    }

    /// A new read of the demo factory reflects the switches you changed.
    static func schedule(_ data: Data, _ method: DeskMethod, _ asked: Asked, now: Int) throws -> Data {
        guard var list = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw LinkError.unreadable
        }
        switch method {
        case .routinesPause: list["paused_at_ms"] = now
        case .routinesResume: list["paused_at_ms"] = nil
        case .routineOn, .routineOff:
            guard let name = asked.name, var rows = list["routines"] as? [[String: Any]],
                  let i = rows.firstIndex(where: { $0["name"] as? String == name })
            else { throw LinkError.unreadable }
            rows[i]["switch"] = method == .routineOn ? "on" : "off"
            list["routines"] = rows
        default: throw LinkError.unreadable
        }
        return try JSONSerialization.data(withJSONObject: list)
    }

    /// What waits for you besides what the mockups have.
    var asks: [Any] { file["asks"] as? [Any] ?? [] }

    func answer(to method: DeskMethod, _ asked: Asked) throws -> Data {
        let given: Any? =
            switch method {
            case .documentList: documents.compactMap { $0["artifact"] }
            case .documentGet: documents.first { $0.info("artifact")["id"] as? Int == asked.id }
            case .fileList:
                files.map { $0.info("file") }.filter { $0["project"] as? String == asked.project }
            case .fileGet: self.file(asked)
            case .memoryList: memories(of: asked.bot ?? "")
            case .botAbout: file.info("about")[asked.bot ?? ""] ?? Self.plain
            // Nothing is kept: the demo says yes, and stays as it is.
            case .atOnceGet, .atOnceSet: ["runs": 3, "most": 10]
            case .settingsSet: ["go_on_after_limit": true]
            case .phoneStatus: file["phones"]
            case .factoryInit: ["id": "shop", "name": "shop", "state": "ok"]
            case .templatePreview: file["template"]
            case .templateInstall: ["name": file.info("template")["name"] ?? "", "switched_off": ["weekly-speed"]]
            case .secretList: file["secrets"]
            case .servers: file["servers"]
            case .serverConnect:
                asked.server == "calendar" ? ["sign_in": "https://calendar.example/allow"] : [:]
            case .phonePairStart:
                ["pairing": "1d", "code": "FORGE1:MADEUP", "expires_ms": 1_800_000_000_000]
            case .phonePairWait: ["name": "Another iPhone", "digits": "482913"]
            case .phonePairConfirm: ["number": 2]
            case .snapshots: file["snapshots"]
            case .workflows: file["workflows"]
            case .doctor: file["checks"]
            case .status: file["status"]
            // `DemoLink` has the projects and the bots.
            case .projectDeletion, .projectDelete, .botDeletion, .botDelete: nil
            case .documentPin, .gitRestore, .cardEdit: [String: Any]()
            case .proposalGet, .proposalEdit:
                ["id": asked.id ?? 0, "file": "SKILL.md", "content": asked.content ?? ""]
            case .runResume, .routineRunNow, .routineOn, .routineOff, .routinesPause, .routinesResume,
                .cardTakeBack, .workflowPause, .workflowResume, .phonePairCancel, .phoneRemove,
                .secretSet, .secretDelete, .serverConnectWait, .serverDisconnect:
                [String: Any]()
            }
        guard let given else { throw LinkError.noAnswer }
        return try JSONSerialization.data(withJSONObject: given)
    }

    /// DemoLink is a DeskLink, so its picture reply is the local whole image.
    func result(to method: ForgeWire.Method, _ asked: Asked, done: Set<Int>) throws -> Data {
        let given: Any?
        switch method {
        case .resultList:
            let all = file["results"] as? [[String: Any]] ?? []
            if let project = asked.project {
                let rows = all.filter { $0["project"] as? String == project && done.contains($0["card"] as? Int ?? 0) }
                    .sorted { ($0["at_ms"] as? Int ?? 0, $0["card"] as? Int ?? 0) > ($1["at_ms"] as? Int ?? 0, $1["card"] as? Int ?? 0) }
                let older = rows.filter { row in
                    guard let before = asked.before else { return true }
                    return (row["at_ms"] as? Int ?? 0, row["card"] as? Int ?? 0) < (before.atMs, before.card)
                }
                let page = Array(older.prefix(asked.limit ?? ResultsParams.maximum))
                var reply: [String: Any] = ["results": page, "total": rows.count]
                if page.count < older.count, let last = page.last {
                    reply["next"] = ["at_ms": last["at_ms"] as? Int ?? 0, "card": last["card"] as? Int ?? 0]
                }
                given = reply
            } else { given = all }
        case .resultPicture: given = Self.picture(asked)
        default: throw LinkError.unreadable
        }
        guard let given else { throw LinkError.noAnswer }
        return try JSONSerialization.data(withJSONObject: given)
    }

    private static func picture(_ asked: Asked) -> [String: Any]? {
        guard let card = asked.card, let side = asked.side?.rawValue,
            let url = Bundle.module.url(forResource: "result-\(card)-\(side)", withExtension: "png"),
            let data = try? Data(contentsOf: url)
        else { return nil }
        return ["mime_type": "image/png", "data": data.base64EncodedString()]
    }

    private var documents: [[String: Any]] { file["documents"] as? [[String: Any]] ?? [] }
    private var files: [[String: Any]] { file["files"] as? [[String: Any]] ?? [] }

    func countFiles(of project: String) -> Int {
        files.count { $0.info("file")["project"] as? String == project }
    }

    func countMemories(of bot: String) -> Int {
        (file.info("memories")[bot] as? [Any])?.count ?? 0
    }

    private func file(_ asked: Asked) -> [String: Any]? {
        let found = files.first {
            let info = $0.info("file")
            return info["project"] as? String == asked.project && info["name"] as? String == asked.name
        }
        guard let found, let versions = found["versions"] as? [[String: Any]],
            let shown = versions.first(where: { asked.version == nil || $0["version"] as? Int == asked.version }),
            let number = shown["version"] as? Int,
            let text = found.info("texts")[String(number)]
        else { return nil }
        return ["file": found.info("file"), "shown": shown, "text": text, "versions": versions]
    }

    /// A bot without a word on it.
    private static var plain: [String: Any] {
        ["told": "", "skills": [Any](), "rules": [Any](), "policies": [Any]()]
    }

    private func memories(of bot: String) -> [String: Any] {
        let its = file.info("memories")[bot] as? [[String: Any]] ?? []
        let gone = file.info("gone")[bot] as? [[String: Any]] ?? []
        return ["memories": its, "gone": gone, "count": its.count, "max": 200]
    }
}

extension [String: Any] {
    fileprivate func info(_ key: String) -> [String: Any] { self[key] as? [String: Any] ?? [:] }
}
