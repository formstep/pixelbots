/// What this app knows of an ask's JSON, field by field, so that it never
/// passes over one it doesn't: an ask that holds more is answered on the Mac
/// (docs/spec-ios.md §6.7). A field stands here once a screen says it, or
/// once it's settled that none has to.
indirect enum Known: Sendable {
    /// Text, a number, or something its type reads whole.
    case value
    /// One of these words.
    case word(Set<String>)
    case each(Known)
    case fields([String: Known])
    /// An object that says by `kind` which fields it has.
    case kinds([String: [String: Known]])

    private struct Key: CodingKey {
        let stringValue: String
        var intValue: Int? { nil }
        init(_ name: String) { stringValue = name }
        init?(stringValue: String) { self.init(stringValue) }
        init?(intValue: Int) { nil }
    }

    /// Whether there's nothing else in it. What isn't there is known.
    func isAll(of decoder: any Decoder) throws -> Bool {
        if case .value = self { return true }
        if try decoder.singleValueContainer().decodeNil() { return true }
        switch self {
        case .value: return true
        case .word(let words):
            return words.contains(try decoder.singleValueContainer().decode(String.self))
        case .each(let known):
            var list = try decoder.unkeyedContainer()
            while !list.isAtEnd {
                guard try known.isAll(of: list.superDecoder()) else { return false }
            }
            return true
        case .fields(let fields):
            return try Self.isAll(of: decoder, fields)
        case .kinds(let kinds):
            let container = try decoder.container(keyedBy: Key.self)
            let kind = try container.decode(String.self, forKey: Key("kind"))
            guard let fields = kinds[kind] else { return false }
            return try Self.isAll(of: decoder, fields.merging(["kind": .value]) { $1 })
        }
    }

    private static func isAll(of decoder: any Decoder, _ fields: [String: Known]) throws -> Bool {
        let container = try decoder.container(keyedBy: Key.self)
        return try container.allKeys.allSatisfy { key in
            guard let known = fields[key.stringValue] else { return false }
            return try known.isAll(of: container.superDecoder(forKey: key))
        }
    }

    private static func values(_ names: String...) -> [String: Known] {
        Dictionary(uniqueKeysWithValues: names.map { ($0, .value) })
    }

    private static func words<Words: RawRepresentable<String> & CaseIterable>(
        _ type: Words.Type
    ) -> Known {
        .word(Set(type.allCases.map(\.rawValue)))
    }
}

// MARK: The asks

extension Known {
    /// As crates/forge-proto/src/approvals.rs has them, in this app's names.
    static let ask = Known.kinds([
        "permission": values("tool", "reason").merging([
            "target": target, "keep": .fields(values("rules", "onlyOnce")),
        ]) { $1 },
        "budget": values("budget", "reached", "more"),
        "gate": values("workflow", "run", "step", "attempt", "card", "commit"),
        "run_start": values("bot", "by", "channel", "run", "text", "trust", "model", "project", "tainted")
            .merging(["folder": .fields(values("name", "linked"))]) { $1 },
        "question": values("about", "question", "choices", "tainted"),
        "mention": values("bot", "channel", "message", "run", "text", "tainted"),
        "done": done,
        "trust": values("path", "sha256", "more", "stale")
            .merging(["change": words(FileNews.self), "diff": diff]) { $1 },
        "proposal": values("bot", "file", "rules", "fromApproval"),
        "skill_change": text("skill"), "brief": text("name"), "decision": text("name"),
        "term": text("term").merging(["avoid": .value]) { $1 },
        "mcp_tools": values("server", "reach", "settings", "known").merging([
            "tools": .each(.fields(values("name", "description", "arguments", "schema", "changed")))
        ]) { $1 },
    ])

    private static let target = Known.kinds([
        "command": values("line", "asking", "cwd")
            .merging(["given": .each(.fields(values("command", "secrets")))]) { $1 },
        "file": values("path").merging(["op": words(FileOp.self), "write": write]) { $1 },
        "card": values("project", "title", "description", "labels", "priority")
            .merging(["ready": .fields(values("assignee", "starts"))]) { $1 },
        "comment": values("card", "text"),
        "move": values(
            "card", "project", "from", "to", "title", "description", "labels", "priority",
            "assignee", "tainted"
        ).merging(["starts": starts, "setsOff": setsOff]) { $1 },
        "edit": values("card", "project", "title", "newTitle")
            .merging(["description": write, "labels": was, "priority": was, "assignee": was]) { $1 },
        "tool": values("server", "tool", "arguments"),
    ])

    private static let diff = Known.each(
        .fields(values("line", "text").merging(["kind": words(DiffLine.Kind.self)]) { $1 }))
    private static let write = Known.fields(
        values("new", "empty", "added", "removed", "more").merging(["diff": diff]) { $1 })
    private static let was = Known.fields(values("was", "now"))
    private static let starts = Known.each(
        .fields(values("card", "title", "bot", "starts", "after")))
    private static let setsOff = Known.each(.fields(values("routine", "starts")))

    private static func text(_ named: String) -> [String: Known] {
        values(named, "bot", "file", "reason", "tainted", "more", "stale")
            .merging(["diff": diff]) { $1 }
    }

    private static let edited: [String: Known] = values("path", "deleted")
        .merging(["lines": .fields(values("added", "removed"))]) { $1 }

    private static let done: [String: Known] = values(
        "card", "title", "workflow", "tainted", "worksOn", "agreedAtMs"
    ).merging([
        "said": .fields(values("bot", "message", "atMs", "text")),
        "edited": .each(.fields(edited)),
        "starts": starts, "setsOff": setsOff,
        "stays": .each(.fields(values("card", "why"))),
        "changed": words(Ask.Done.Changed.self),
        "missed": .fields(values("onto", "why", "atMs", "again")),
        "branch": .fields(
            values("name", "onto", "byPullRequest").merging([
                "changed": .fields(values("files", "added", "removed")),
                "files": .each(.fields(["file": .fields(edited), "both": .value])),
                "new": .each(.fields(edited)),
                "comesIn": .fields(
                    values(
                        "checks", "after", "ahead", "folder", "yours", "inTheWay", "gone",
                        "unlinked")),
            ]) { $1 }),
    ]) { $1 }
}
