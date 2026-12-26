import Foundation
import Testing

@testable import ForgeWire

/// Each kind with every field it can have, as crates/forge-proto writes it.
enum Asks {
    static let diff = """
        [{"kind": "gap", "line": 6, "text": ""}, {"kind": "kept", "line": 7, "text": "a"},
         {"kind": "removed", "line": 8, "text": "b"}, {"kind": "added", "line": 8, "text": "c"}]
        """
    static let write = """
        {"new": false, "empty": false, "added": 1, "removed": 1, "diff": \(diff), "more": 12}
        """
    static let starts = """
        [{"card": 62, "title": "Export CSV", "bot": "developer", "starts": "workflow feature", "after": [61]}]
        """
    static let setsOff = #"[{"routine": "draft", "starts": "writer"}]"#

    static func permission(_ target: String) -> String {
        """
        {"kind": "permission", "tool": "t", "target": \(target), "reason": "why",
         "keep": {"only_once": "it's one"}}
        """
    }

    static let targets = [
        "command": """
        {"kind": "command", "line": "cargo test", "asking": ["cargo test"], "cwd": "/shop",
         "given": [{"command": "env", "secrets": ["TOKEN"]}]}
        """,
        "file": #"{"kind": "file", "op": "write", "path": "a.rs", "write": \#(write)}"#,
        "card": """
        {"kind": "card", "project": "shop", "title": "Export", "description": "x",
         "labels": ["ui"], "priority": "high", "ready": {"assignee": "qa", "starts": "a run of qa"}}
        """,
        "comment": #"{"kind": "comment", "card": 62, "text": "x"}"#,
        "move": """
        {"kind": "move", "card": 61, "project": "shop", "from": "in_progress",
         "to": {"id": "sent", "name": "Sent", "as": "done"}, "title": "Orders", "description": "x",
         "labels": ["api"], "priority": "high", "assignee": {"bot": "qa"}, "starts": \(starts),
         "sets_off": \(setsOff), "tainted": true}
        """,
        "edit": """
        {"kind": "edit", "card": 61, "project": "shop", "title": "Export", "new_title": "Exports",
         "description": \(write), "labels": {"was": [], "now": ["api"]},
         "priority": {"was": "low", "now": "high"}, "assignee": {"was": {"bot": "qa"}, "now": null}}
        """,
        "tool": #"{"kind": "tool", "server": "gmail", "tool": "send", "arguments": "{}"}"#,
    ]

    static func text(_ kind: String, _ named: String) -> String {
        """
        {"kind": "\(kind)", "bot": "qa", \(named), "file": "f.md", "reason": "why",
         "tainted": true, "diff": \(diff), "more": 2, "stale": false}
        """
    }

    private static let edited = """
        {"path": "a.rs", "lines": {"added": 84, "removed": 3}, "deleted": false}
        """

    static let others = [
        "budget": #"{"kind": "budget", "budget": "tool_calls", "reached": "its budget", "more": "150"}"#,
        "gate": """
        {"kind": "gate", "workflow": "feature", "run": 3, "step": "approve", "attempt": 1,
         "card": 61, "commit": "1a2b3c4d5e"}
        """,
        "run_start": """
        {"kind": "run_start", "bot": "qa", "by": "lead", "channel": "shop", "run": 5, "text": "x",
         "trust": "bot", "model": "sonnet", "project": "shop",
         "folder": {"name": "shop", "linked": true}, "tainted": true}
        """,
        "question": """
        {"kind": "question", "about": "which", "question": "Which?", "choices": ["a"], "tainted": false}
        """,
        "mention": """
        {"kind": "mention", "bot": "lead", "channel": "shop", "message": "m", "run": 5,
         "text": "@you", "tainted": false}
        """,
        "trust": """
        {"kind": "trust", "path": "bot.toml", "change": "changed", "sha256": "x", "diff": \(diff),
         "more": 0, "stale": false}
        """,
        "proposal": """
        {"kind": "proposal", "bot": "qa", "file": "bot.toml", "rules": ["ls"], "from_approval": 3}
        """,
        "skill_change": text("skill_change", #""skill": "tests""#),
        "brief": text("brief", #""name": "export""#),
        "decision": text("decision", #""name": "export""#),
        "term": text("term", #""term": "order", "avoid": ["purchase"]"#),
        "mcp_tools": """
        {"kind": "mcp_tools", "server": "gmail", "reach": "npx x", "settings": ["env = []"],
         "known": false, "tools": [{"name": "send", "description": "x", "arguments": ["to"],
         "schema": "{}", "changed": false}]}
        """,
        "done": """
        {"kind": "done", "card": 80, "title": "Export", "workflow": "feature",
         "said": {"bot": "developer", "message": "m1", "at_ms": 1, "text": "It works."},
         "tainted": true, "edited": [\(edited)],
         "branch": {"name": "forge/card-80", "onto": "main",
            "changed": {"files": 3, "added": 156, "removed": 5},
            "files": [{"file": \(edited), "both": true}], "new": [\(edited)],
            "comes_in": {"checks": ["cargo test"], "after": 79, "ahead": 4, "folder": "/shop",
                "yours": {"on_branch": "fix"}, "in_the_way": ["a.rs"], "gone": false, "unlinked": false},
            "by_pull_request": false},
         "starts": \(starts), "stays": [{"card": 84, "why": "it has no bot"}],
         "sets_off": \(setsOff), "works_on": "developer", "changed": "starts", "agreed_at_ms": 5,
         "missed": {"onto": "main", "why": "gone", "at_ms": 7, "again": true}}
        """,
    ]

    static let all = targets.mapValues(permission).merging(others) { $1 }

    static func info(_ ask: String) throws -> ApprovalInfo {
        try Wire.decode(
            ApprovalInfo.self,
            from: Data(
                """
                {"id": 3, "status": "pending", "run": 5, "requested_by": "qa", "channel": "#85",
                 "ask": \(ask), "answer": null, "created_at_ms": 7}
                """.utf8))
    }
}

@Test(arguments: Asks.all.keys.sorted())
func anAskIsReadWhole(kind: String) throws {
    let info = try Asks.info(#require(Asks.all[kind]))
    #expect(!info.holdsMore)
    if case .other = info.ask { Issue.record("\(kind) wasn't read") }
}

/// Wherever in it a newer Forge puts something, the app says that it can't
/// show all of it.
@Test(arguments: Asks.all.keys.sorted())
func anAskWithAFieldTheAppDoesntKnowSaysSo(kind: String) throws {
    let whole = try JSONSerialization.jsonObject(with: Data(#require(Asks.all[kind]).utf8))
    let more = withOneMore(whole)
    #expect(more.count >= 1)
    for more in more {
        let json = String(decoding: try JSONSerialization.data(withJSONObject: more), as: UTF8.self)
        #expect(try Asks.info(json).holdsMore, "\(json)")
    }
}

/// `json` with a new field in each of its objects, one at a time.
private func withOneMore(_ json: Any) -> [Any] {
    if let list = json as? [Any] {
        return list.indices.flatMap { at in
            withOneMore(list[at]).map { changed in
                var list = list
                list[at] = changed
                return list as Any
            }
        }
    }
    guard var object = json as? [String: Any] else { return [] }
    // What these hold is one value, which its type reads whole.
    let deeper = object.filter { !["to", "assignee", "yours", "was"].contains($0.key) }
    let below = deeper.flatMap { key, value in
        withOneMore(value).map { changed in
            var object = object
            object[key] = changed
            return object as Any
        }
    }
    object["surprise"] = 1
    return below + [object]
}

@Test func aWordTheAppDoesntKnowIsMoreToo() throws {
    let rename = Asks.permission(#"{"kind": "file", "op": "rename", "path": "a"}"#)
    #expect(try Asks.info(rename).holdsMore)
    let robot = try Asks.info(Asks.permission(#"{"kind": "robot"}"#))
    #expect(robot.holdsMore)
    #expect(robot.ask == .permission(.init(target: .other("robot"), reason: "why")))
}

/// Never left out by forged, so without it the ask can't be read, and stands
/// as something new. The others in the list still show.
@Test func aMoveThatDoesntSayWhatItStartsIsNotGuessedAt() throws {
    let move = try #require(Asks.targets["move"])
        .replacing(#""starts": \#(Asks.starts),"#, with: "")
    #expect(try Asks.info(Asks.permission(move)).ask == .other("permission"))
    #expect(try Asks.info(#"{"kind": "oracle", "x": 1}"#).ask == .other("oracle"))
    #expect(try Asks.info(#"{"kind": "oracle", "x": 1}"#).holdsMore)
}
