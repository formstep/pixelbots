/// What a bot did with a tool, in words: a verb, and what it did it to. A
/// port of `words` in crates/forge/src/tui/activity.rs, which its fixture,
/// crates/forge/tests/phone/steps.json, keeps the same. No name Forge has
/// for a tool shows; one it doesn't know is said as it is.
public struct Step: Hashable, Sendable {
    public let verb: String
    public let on: String
    public let isFailed: Bool
    let sort: Sort

    /// What a line that sums steps up counts apart.
    enum Sort: CaseIterable {
        case read, edited, comments, ran, other
    }

    /// `summary` is the step's line in the journal: the tool's name first,
    /// as a rule.
    public init(tool: String, summary: String, isFailed: Bool = false) {
        let tool = flowing(tool)
        let summary = flowing(summary)
        let on = summary.hasPrefix(tool)
            ? String(summary.dropFirst(tool.count).drop { $0 == " " }) : summary
        self.isFailed = isFailed
        (verb, self.on) = Self.words(tool, on)
        sort =
            switch tool {
            case "read_file", "list_files", "search_files", "list_kept_files", "read_kept_file":
                .read
            // No file, and no count: a long card is read in parts.
            case "read_card_comments": .comments
            // One that writes a project's file is no edit, as on the Mac:
            // that's of the project's folder.
            case "write_file", "edit_file", "delete_file": .edited
            case "run_command": .ran
            default: .other
            }
    }

    private static func words(_ tool: String, _ on: String) -> (String, String) {
        switch tool {
        // One from before its tool was kept apart says it all itself.
        case "": return ("", on)
        case "read_file": return ("read", on)
        case "list_files": return ("list", on)
        case "search_files": return ("search", on)
        case "write_file": return ("write", on)
        case "edit_file": return ("edit", on)
        case "delete_file": return ("delete", on)
        case "run_command": return ("run", on)
        // Forged says `Export in shop` of one in another project.
        case "create_card", "create_card_in_project": return ("create", "card \(on)")
        case "create_ready_card": return ("create", "Ready card \(on)")
        case "comment_on_card": return ("comment", "on \(on)")
        case "read_card_comments": return ("read", "comments on \(on)")
        case "move_card", "move_card_to_project": return ("move", "card \(on)")
        case "edit_card": return ("edit", "card \(on)")
        case "propose_project": return ("propose", "project \(on)")
        case "change_project": return ("propose", "change to project \(on)")
        case "read_bot": return ("read", "bot \(on)")
        case "propose_bot": return ("propose", "bot \(on)")
        case "change_bot": return ("propose", "instructions for \(on)")
        case "read_skill": return ("read", "skill \(on)")
        // Forged says a path in the factory or a term, and nothing of the
        // list.
        case "read_knowledge" where on.isEmpty: return ("list", "the factory's knowledge")
        case "read_knowledge" where on.contains("/"): return ("read", on)
        case "read_knowledge": return ("read", "term \(on)")
        case "propose_new_skill": return ("propose", "new skill \(on)")
        case "propose_skill_change": return ("propose", "change to skill \(on)")
        case "propose_brief": return ("propose", "brief \(on)")
        case "propose_glossary_term":
            // The journal has the glossary's path before the term.
            let parts = on.split(separator: ": ", maxSplits: 1, omittingEmptySubsequences: false)
            return ("propose", "term \(parts.last ?? "")")
        case "propose_adr": return ("propose", "decision \(on)")
        case "save_memory": return ("save", "memory: \(on)")
        case "drop_memory": return ("drop", "memory \(on)")
        case "judge_memories": return ("judge", "memories: \(on)")
        case "find_memories": return ("find", "memory: \(on)")
        case "leave_note": return ("leave", "note \(on)")
        case "show_result": return ("show", "result: \(on)")
        case "list_kept_files": return ("list", "the project's files")
        case "read_kept_file": return ("read", "project file \(on)")
        case "write_kept_file": return ("write", "project file \(on)")
        case "remove_kept_file": return ("remove", "project file \(on)")
        case "ask_bot": return ("ask", on)
        case "ask_you": return ("ask", "you \(on)")
        case "factory_overview": return ("read", overview(on))
        case "finish_setup": return ("finish", "setup")
        default:
            let parts = tool.split(separator: "__", maxSplits: 1, omittingEmptySubsequences: false)
            return parts.count == 2
                ? ("call", "\(parts[0]) \(parts[1]) \(on)") : ("use", "\(tool) \(on)")
        }
    }

    private static func overview(_ part: String) -> String {
        switch part {
        case "board": "the boards"
        case "runs": "the runs"
        case "waiting": "what waits for you"
        case "next": "what's next"
        // The whole, or a part it hasn't.
        default: "how the factory is"
        }
    }
}

extension [Step] {
    /// "read 2 files, edited 1, ran 1 command, 1 failed", with the messages
    /// the bot wrote on the way before that. Files are named once, by what
    /// comes first; what failed is counted among the rest too, and last.
    public func summed(earlier messages: Int = 0) -> String {
        var parts: [String] = []
        if messages > 0 { parts.append(counted(messages, "earlier message")) }
        var saysFiles = false
        for sort in Step.Sort.allCases {
            let count = count { $0.sort == sort }
            guard count > 0 else { continue }
            switch sort {
            case .read, .edited:
                let verb = sort == .read ? "read" : "edited"
                parts.append("\(verb) \(saysFiles ? "\(count)" : counted(count, "file"))")
                saysFiles = true
            case .comments: parts.append("read comments")
            case .ran: parts.append("ran \(counted(count, "command"))")
            case .other: parts.append(counted(count, "other step"))
            }
        }
        let failed = count(where: \.isFailed)
        if failed > 0 { parts.append("\(failed) failed") }
        return parts.joined(separator: ", ")
    }
}

private func counted(_ count: Int, _ thing: String) -> String {
    "\(count) \(thing)\(count == 1 ? "" : "s")"
}
