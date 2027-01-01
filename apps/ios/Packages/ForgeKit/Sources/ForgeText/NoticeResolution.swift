import ForgeWire

extension MessageInfo {
    /// A gone ask keeps its complete line. Only the structured ending can
    /// remove one; a mention's Seen and Dismiss both merely clear it.
    var omitsNotice: Bool {
        guard authorKind == .known(.forge), approval != nil, let ended else { return false }
        switch ended.how {
        case .superseded: return true
        case .expired, .unknown: return false
        case .answered(let answer, let edited):
            guard ["once", "run", "mac", "team", "deny"].contains(answer) else { return false }
            if ended.kind == "mention" { return true }
            guard answer != "deny", !edited, ["once", "run"].contains(answer) else { return false }
            return ["permission", "budget", "run_start"].contains(ended.kind)
        }
    }

    /// When no durable answer line follows, the retained ask says how it
    /// ended. Missing/unknown resolutions keep the original line whole.
    func resolvedNotice() -> MessageInfo {
        guard authorKind == .known(.forge), let ask = approval?.asks, let ended else { return self }
        let ending: String
        switch ended.how {
        case .expired: ending = "expired"
        case .answered(let answer, let edited):
            switch answer {
            case "deny": ending = "denied"
            case "once": ending = ended.kind == "question" ? "answered" : "allowed once"
            case "run": ending = "allowed for the run"
            case "mac": ending = "allowed on this Mac"
            case "team": ending = "allowed for the team"
            default: return self
            }
            var drawn = self
            drawn.text = "\(noticeHead(ask.what, command: ended.command)) · \(ending)\(edited ? " · edited command" : "")"
            return drawn
        case .superseded, .unknown: return self
        }
        var drawn = self
        drawn.text = "\(noticeHead(ask.what, command: ended.command)) · \(ending)"
        return drawn
    }
}

private func noticeHead(_ what: String, command: Bool) -> String {
    if command, let line = what.firstIndex(where: \.isNewline) { return String(what[..<line]) + "…" }
    return inALine(what)
}
