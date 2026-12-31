import ForgeWire
import Foundation

/// Each kind of ask as crates/forge-proto writes it, with every field it can
/// have: where one leaves no room for another, in a sample of its own.
public enum Asks {
    static let diff = """
        [{"kind": "gap", "line": 6, "text": ""}, {"kind": "kept", "line": 7, "text": "a"},
         {"kind": "removed", "line": 8, "text": "b"}, {"kind": "added", "line": 8, "text": "c"}]
        """

    static func write(more: Int = 0) -> String {
        """
        {"new": false, "empty": false, "added": 1, "removed": 1, "diff": \(diff), "more": \(more)}
        """
    }

    public static let starts = """
        [{"card": 62, "title": "Export CSV", "bot": "developer", "starts": "workflow feature", "after": [61]}]
        """
    public static let setsOff = #"[{"routine": "draft", "starts": "writer"}]"#

    public static func permission(_ target: String) -> String {
        permission(target, keep: #"{"only_once": "it's one"}"#)
    }

    static func permission(_ target: String, keep: String) -> String {
        #"{"kind": "permission", "tool": "t", "target": \#(target), "reason": "why", "keep": \#(keep)}"#
    }

    /// `to` is a column in the wire's words.
    public static func move(
        from: String = #""in_progress""#, to: String, starts: String = starts,
        setsOff: String = setsOff, assignee: String = #"{"bot": "qa"}"#
    ) -> String {
        """
        {"kind": "move", "card": 61, "project": "shop", "from": \(from), "to": \(to),
         "title": "Orders", "description": "x", "labels": ["api"], "priority": "high",
         "assignee": \(assignee), "starts": \(starts), "sets_off": \(setsOff), "tainted": true}
        """
    }

    static func edit(assignee: String) -> String {
        """
        {"kind": "edit", "card": 61, "project": "shop", "title": "Export", "new_title": "Exports",
         "description": \(write()), "labels": {"was": ["ui"], "now": ["api"]},
         "priority": {"was": "low", "now": "high"}, "assignee": \(assignee)}
        """
    }

    static let targets = [
        "command": [
            """
            {"kind": "command", "line": "cargo test", "asking": ["cargo test"], "cwd": "/shop",
             "given": [{"command": "env", "secrets": ["TOKEN"]}]}
            """
        ],
        "file": [
            #"{"kind": "file", "op": "write", "path": "a.rs", "write": \#(write())}"#,
            #"{"kind": "file", "op": "write", "path": "a.rs", "write": \#(write(more: 12))}"#,
        ],
        "card": [
            """
            {"kind": "card", "project": "shop", "title": "Export", "description": "x",
             "labels": ["ui"], "priority": "high", "ready": {"assignee": "qa", "starts": "a run of qa"}}
            """
        ],
        "comment": [#"{"kind": "comment", "card": 62, "text": "x"}"#],
        "move": [
            move(to: #"{"id": "sent", "name": "Sent", "as": "done"}"#),
            move(
                from: #"{"id": "new", "name": "New", "as": "backlog"}"#, to: #""ready""#,
                starts: "[]", setsOff: "[]", assignee: #""you""#),
            move(to: #"{"id": "sent", "name": "Sent", "as": "done"}"#, starts: "[]", setsOff: "[]"),
        ],
        "edit": [
            edit(assignee: #"{"was": {"bot": "qa"}, "now": null}"#),
            edit(assignee: #"{"was": "you", "now": {"bot": "qa"}}"#),
            edit(assignee: #"{"was": null, "now": "you"}"#),
        ],
        "tool": [#"{"kind": "tool", "server": "gmail", "tool": "send", "arguments": "{}"}"#],
    ]

    static func text(_ kind: String, _ named: String) -> [String] {
        [
            """
            {"kind": "\(kind)", "bot": "qa", \(named), "file": "f.md", "reason": "why",
             "tainted": true, "diff": \(diff), "more": 2, "stale": false}
            """
        ]
    }

    private static let edited = """
        {"path": "a.rs", "lines": {"added": 84, "removed": 3}, "deleted": false}
        """

    // MARK: Whether a card is done

    public static func missed(_ why: String, again: Bool = false) -> String {
        #"{"onto": "main", "why": \#(why), "at_ms": 95400000, "again": \#(again)}"#
    }

    public static func comesIn(
        yours: String = #""along""#, inTheWay: String = "[]", gone: Bool = false, unlinked: Bool = false
    ) -> String {
        """
        {"checks": ["cargo test"], "after": 79, "ahead": 4, "folder": "/shop", "yours": \(yours),
         "in_the_way": \(inTheWay), "gone": \(gone), "unlinked": \(unlinked)}
        """
    }

    public static func branch(
        _ comesIn: String = comesIn(), files: String? = nil, changed: Int = 3,
        byPullRequest: Bool = false
    ) -> String {
        """
        {"name": "forge/card-80", "onto": "main",
         "changed": {"files": \(changed), "added": 156, "removed": 5},
         "files": \(files ?? #"[{"file": \#(edited), "both": true}]"#), "new": [\(edited)],
         "comes_in": \(comesIn), "by_pull_request": \(byPullRequest)}
        """
    }

    public static func done(branch: String = branch(), missed: String = "null") -> String {
        """
        {"kind": "done", "card": 80, "title": "Export", "workflow": "feature",
         "said": {"bot": "developer", "message": "m1", "at_ms": 1, "text": "It works."},
         "tainted": true, "edited": [\(edited)], "branch": \(branch), "starts": \(starts),
         "stays": [{"card": 84, "why": "it has no bot"}], "sets_off": \(setsOff),
         "works_on": "developer", "changed": "starts", "agreed_at_ms": 95400000,
         "missed": \(missed)}
        """
    }

    private static let check = """
        {"check": {"command": "cargo test", "ran_out_ms": 1800000, "printed": "one\\ntwo"}}
        """
    private static let trouble = """
        {"other": {"said": "Git refused to merge it", "to_do": "Try again.", "printed": "fatal",
                   "moved": false}}
        """

    static let dones = [
        done(missed: missed(check)),
        done(branch: branch(comesIn(yours: #"{"on_branch": "fix"}"#, inTheWay: #"["a.rs", "b.rs"]"#))),
        done(branch: branch(comesIn(yours: #"{"behind": "fatal"}"#)), missed: missed(trouble)),
        done(branch: "null", missed: missed(#"{"conflicts": {"files": ["a.rs"]}}"#)),
        done(branch: branch("null", byPullRequest: true)),
        done(branch: branch(files: "null", changed: 0)),
        done(branch: branch(comesIn(gone: true)), missed: missed(#""gone""#, again: true)),
        done(
            branch: branch(comesIn(unlinked: true)),
            missed: missed(#"{"in_the_way": {"files": ["a.rs"]}}"#)),
    ]

    static let others = [
        "comment, kept": [
            permission(#"{"kind": "comment", "card": 62, "text": "x"}"#, keep: #"{"rules": ["comment"]}"#)
        ],
        "budget": [#"{"kind": "budget", "budget": "tool_calls", "reached": "its budget", "more": "150"}"#],
        "gate": [
            """
            {"kind": "gate", "workflow": "feature", "run": 3, "step": "approve", "attempt": 1,
             "card": 61, "commit": "1a2b3c4d5e"}
            """
        ],
        "run_start": [
            """
            {"kind": "run_start", "bot": "qa", "by": "lead", "channel": "shop", "run": 5, "text": "x",
             "trust": "bot", "model": "sonnet", "project": "shop",
             "folder": {"name": "shop", "linked": true}, "tainted": true}
            """
        ],
        "question": [
            """
            {"kind": "question", "about": "which", "question": "Which?", "choices": ["a"], "tainted": false}
            """
        ],
        "mention": [
            """
            {"kind": "mention", "bot": "lead", "channel": "shop", "message": "m", "run": 5,
             "text": "@you", "tainted": false}
            """
        ],
        "trust": [
            """
            {"kind": "trust", "path": "bot.toml", "change": "changed", "sha256": "x", "diff": \(diff),
             "more": 0, "stale": false}
            """
        ],
        "proposal": [
            #"{"kind": "proposal", "bot": "qa", "file": "bot.toml", "rules": ["ls"], "from_approval": 3}"#
        ],
        "skill_change": text("skill_change", #""skill": "tests""#),
        "brief": text("brief", #""name": "export""#),
        "decision": text("decision", #""name": "export""#),
        "term": text("term", #""term": "order", "avoid": ["purchase"]"#),
        "mcp_tools": [
            """
            {"kind": "mcp_tools", "server": "gmail", "reach": "npx x", "settings": ["env = []"],
             "known": false, "tools": [{"name": "send", "description": "x", "arguments": ["to"],
             "schema": "{}", "changed": false}]}
            """
        ],
        "plan": [
            """
            {"kind": "plan", "by": "lead", "project": "csv", "instructions": "x", "bots": ["qa"],
             "new_bots": [\(newBot)], "folder": "shop", "path": "/shop", "tainted": false, "stale": "it changed",
             "cards": [{"title": "Export", "text": "x", "bot": "qa", "after": [], "then": "starts",
                        "work": "a run of qa"},
                       {"title": "Check", "text": "x", "bot": "qa", "after": [1], "then": "waits",
                        "work": "workflow feature"}],
             "sets_off": \(plansSetOff)}
            """
        ],
        "project_change": [
            """
            {"kind": "project_change", "by": "lead", "project": "shop", "instructions": \(diff),
             "bots": {"was": ["qa"], "now": ["ops"]}, "tainted": false, "stale": "it changed"}
            """
        ],
        "new_bot": [
            #"{"kind": "new_bot", "by": "lead", "bot": \#(newBot), "stale": "it changed"}"#
        ],
        "bot_change": [
            """
            {"kind": "bot_change", "by": "lead", "bot": "qa", "file": "bots/qa/system.md",
             "instructions": \(diff), "again": true, "changed": false, "stale": "it changed"}
            """
        ],
        "read_code": [#"{"kind": "read_code", "bot": "lead", "folder": "~/git/shop"}"#],
        "done": dones,
    ]

    private static let newBot = """
        {"id": "docs", "name": "Handbook", "job": "Writes it", "may": "read your files",
         "asks": "before it changes one", "never": "pushes", "instructions": "Step by step."}
        """

    private static let plansSetOff = #"[{"routine": "sort", "starts": "triage", "cards": [2]}]"#

    public static let all: [String: [String]] =
        targets.mapValues { $0.map(permission) }.merging(others) { $1 }

    public static func info(_ ask: String, by bot: String = "qa") throws -> ApprovalInfo {
        try Wire.decode(
            ApprovalInfo.self,
            from: Data(
                """
                {"id": 3, "status": "pending", "run": 148, "requested_by": "\(bot)", "channel": "#85",
                 "ask": \(ask), "answer": null, "created_at_ms": 95460000}
                """.utf8))
    }

    /// The samples of a kind with a field no Forge sends yet in each of their
    /// objects, one at a time.
    public static func withOneMore(_ kind: String) throws -> [String] {
        try (all[kind] ?? []).flatMap { ask in
            try withOneMore(JSONSerialization.jsonObject(with: Data(ask.utf8))).map(text)
        }
    }

    public static func text(_ json: Any) throws -> String {
        String(decoding: try JSONSerialization.data(withJSONObject: json), as: UTF8.self)
    }

    private static func withOneMore(_ json: Any) -> [Any] {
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
        let below = object.flatMap { key, value in
            withOneMore(value).map { changed in
                var object = object
                object[key] = changed
                return object as Any
            }
        }
        object["surprise"] = 1
        return below + [object]
    }
}
