/// What this app knows of an ask's JSON, field by field, so that it never
/// passes over one it doesn't: an ask that holds more is answered on the Mac
/// (docs/spec-ios.md §6.7). A field stands here once a screen says it, or
/// with why none does. ForgeTextTests/KnownTests.swift holds the screen to it.
indirect enum Known: Sendable {
    /// Text, a number, a yes or no, or a list of them, which a screen says.
    case value
    /// One of these words.
    case word(Set<String>)
    /// One of these words, or else that.
    case wordOr(Set<String>, Known)
    case each(Known)
    case fields([String: Known])
    /// An object with one of these fields, which says what it is.
    case one([String: Known])
    /// An object that says by `kind` which fields it has.
    case kinds([String: [String: Known]])
    /// No screen says it, and why that's all right.
    case unsaid(String, Known)

    private struct Key: CodingKey {
        let stringValue: String
        var intValue: Int? { nil }
        init(_ name: String) { stringValue = name }
        init?(stringValue: String) { self.init(stringValue) }
        init?(intValue: Int) { nil }
    }

    /// Whether there's nothing else in it. What isn't there is known, and
    /// what can't be read isn't.
    func isAll(of decoder: any Decoder) -> Bool {
        if (try? decoder.singleValueContainer())?.decodeNil() == true { return true }
        switch self {
        case .value:
            if (try? decoder.container(keyedBy: Key.self)) != nil { return false }
            return Self.isAll(ofList: decoder, .value) ?? true
        case .word(let words):
            return Self.word(decoder).map(words.contains) ?? false
        case .wordOr(let words, let known):
            return Self.word(decoder).map(words.contains) ?? known.isAll(of: decoder)
        case .each(let known):
            return Self.isAll(ofList: decoder, known) ?? false
        case .fields(let fields):
            return Self.isAll(of: decoder, fields)
        case .one(let fields):
            let container = try? decoder.container(keyedBy: Key.self)
            return container?.allKeys.count == 1 && Self.isAll(of: decoder, fields)
        case .kinds(let kinds):
            guard let container = try? decoder.container(keyedBy: Key.self),
                let kind = try? container.decode(String.self, forKey: Key("kind")),
                let fields = kinds[kind]
            else { return false }
            return Self.isAll(of: decoder, fields.merging(["kind": .value]) { $1 })
        case .unsaid(_, let known):
            return known.isAll(of: decoder)
        }
    }

    private static func word(_ decoder: any Decoder) -> String? {
        try? decoder.singleValueContainer().decode(String.self)
    }

    /// None if it's no list.
    private static func isAll(ofList decoder: any Decoder, _ known: Known) -> Bool? {
        guard var list = try? decoder.unkeyedContainer() else { return nil }
        while !list.isAtEnd {
            guard let one = try? list.superDecoder(), known.isAll(of: one) else { return false }
        }
        return true
    }

    private static func isAll(of decoder: any Decoder, _ fields: [String: Known]) -> Bool {
        guard let container = try? decoder.container(keyedBy: Key.self) else { return false }
        return container.allKeys.allSatisfy { key in
            guard let known = fields[key.stringValue],
                let field = try? container.superDecoder(forKey: key)
            else { return false }
            return known.isAll(of: field)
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

extension [String: Known] {
    fileprivate func and(_ more: Self) -> Self { merging(more) { $1 } }
}

// MARK: The asks

extension Known {
    /// As crates/forge-proto/src/approvals.rs has them, in this app's names.
    static let ask = Known.kinds([
        "permission": values("reason").and([
            "tool": .unsaid("the head says what it would do", .value),
            "target": target,
            "keep": .unsaid(
                "a phone answers this once and keeps no rule", .one(values("rules", "onlyOnce"))),
        ]),
        "budget": values("reached", "more").and([
            "budget": .unsaid("`reached` says which", .value)
        ]),
        "gate": values("workflow", "run", "step", "card", "commit").and([
            "attempt": .unsaid("the Mac doesn't say it either", .value)
        ]),
        "run_start": values("bot", "by", "channel", "text", "model", "project", "tainted").and([
            "folder": .fields(values("name", "linked")),
            "run": .unsaid("the Mac doesn't say it either", .value),
            "trust": .unsaid("a fact says whose words they are, and a warning if it's tainted", .value),
        ]),
        "question": values("about", "question", "choices", "tainted"),
        "mention": values("bot", "channel", "text", "tainted").and([
            "message": .unsaid("an id", .value),
            "run": .unsaid("the Mac doesn't say it either", .value),
        ]),
        "done": done,
        "trust": values("path", "more", "stale").and([
            "change": words(FileNews.self), "diff": diff,
            "sha256": .unsaid("a number for a machine: the change says what's new", .value),
        ]),
        "proposal": values("bot", "file", "rules").and([
            "fromApproval": .unsaid("an id", .value)
        ]),
        "skill_change": text("skill"), "brief": text("name"), "decision": text("name"),
        "term": text("term").and(values("avoid")),
        "mcp_tools": values("server", "reach", "settings", "known").and([
            "tools": .each(
                .fields(
                    values("name", "description", "arguments", "changed").and([
                        "schema": .unsaid("a note says that there's one, on the Mac", .value)
                    ])))
        ]),
        "plan": values(
            "by", "project", "instructions", "bots", "folder", "path", "tainted", "stale"
        ).and([
            "cards": .each(
                .fields(
                    values("title", "text", "bot", "after").and([
                        "then": words(Ask.Plan.Then.self),
                        "work": .value,
                    ]))),
            "setsOff": .each(.fields(values("routine", "starts", "cards"))),
            "newBots": .each(.fields(newBot)),
        ]),
        "new_bot": values("by", "stale").and(["bot": .fields(newBot)]),
        "bot_change": values("by", "bot", "file", "again", "changed", "stale").and([
            "instructions": diff
        ]),
        "read_code": values("bot", "folder"),
        "project_change": values("by", "project", "tainted", "stale").and([
            "instructions": diff, "bots": was(.value),
        ]),
    ])

    private static let newBot = values(
        "id", "name", "job", "may", "asks", "never", "instructions")

    private static let target = Known.kinds([
        "command": values("line", "asking", "cwd").and([
            "given": .each(.fields(values("command", "secrets")))
        ]),
        "file": values("path").and(["op": words(FileOp.self), "write": write]),
        "card": values("project", "title", "description", "labels", "priority").and([
            "ready": .fields(values("assignee", "starts"))
        ]),
        "comment": values("card", "text"),
        "move": values(
            "card", "project", "title", "description", "labels", "priority", "tainted"
        ).and([
            "from": column(.unsaid("only where it goes decides what starts", words(CardColumn.self))),
            "to": column(words(CardColumn.self)),
            "assignee": actor, "starts": .each(.fields(start)), "setsOff": setsOff,
        ]),
        "edit": values("card", "project", "title", "newTitle").and([
            "description": write, "labels": was(.value), "priority": was(.value),
            "assignee": was(actor),
        ]),
        "tool": values("server", "tool", "arguments"),
    ])

    private static func column(_ actsAs: Known) -> Known {
        .wordOr(
            Set(CardColumn.allCases.map(\.rawValue)),
            .fields(["id": .unsaid("its name says it", .value), "name": .value, "as": actsAs]))
    }

    private static let actor = Known.wordOr(["you", "forge"], .one(values("bot")))
    private static let diff = Known.each(
        .fields(values("line", "text").and(["kind": words(DiffLine.Kind.self)])))
    private static let write = Known.fields(
        values("new", "empty", "added", "removed", "more").and(["diff": diff]))
    private static func was(_ known: Known) -> Known { .fields(["was": known, "now": known]) }
    private static let start = values("card", "title", "bot", "starts", "after")
    private static let setsOff = Known.each(.fields(values("routine", "starts")))

    private static func text(_ named: String) -> [String: Known] {
        values(named, "bot", "file", "reason", "tainted", "more", "stale").and(["diff": diff])
    }

    // MARK: Whether a card is done

    private static let edited = Known.fields(
        values("path", "deleted").and(["lines": .fields(values("added", "removed"))]))

    private static let done: [String: Known] = values(
        "card", "title", "workflow", "tainted", "worksOn", "agreedAtMs"
    ).and([
        "said": .fields(
            values("bot", "text").and([
                "message": .unsaid("an id", .value),
                "atMs": .unsaid("`asked` says when, and it's asked right after", .value),
            ])),
        "edited": .each(edited),
        "starts": .each(
            .fields(start.and(["title": .unsaid("the Mac says its number only, too", .value)]))),
        "setsOff": setsOff,
        "stays": .each(.fields(values("card", "why"))),
        "changed": words(Ask.Done.Changed.self),
        "missed": .fields(values("onto", "atMs", "again").and(["why": why])),
        "branch": .fields(
            values("name", "onto", "byPullRequest").and([
                "changed": .fields(
                    values("files").and([
                        "added": .unsaid("each file says its own", .value),
                        "removed": .unsaid("each file says its own", .value),
                    ])),
                "files": .each(.fields(["file": edited, "both": .value])),
                "new": .each(edited),
                "comesIn": .fields(
                    values("checks", "after", "ahead", "folder", "inTheWay", "gone", "unlinked")
                        .and(["yours": yours])),
            ])),
    ])

    /// Why its work didn't come in.
    private static let why = Known.wordOr(
        ["gone", "unlinked"],
        .one([
            "conflicts": .fields(values("files")),
            "check": .fields(values("command", "ranOutMs", "printed")),
            "inTheWay": .fields([
                "files": .unsaid("`comes_in` says which are in the way now", .value)
            ]),
            "other": .fields(values("said", "toDo", "printed", "moved")),
        ]))

    private static let yours = Known.wordOr(
        ["along", "on_none"],
        .one([
            "onBranch": .value,
            "behind": .unsaid("the Mac says that they stay and not why, too", .value),
        ]))
}
