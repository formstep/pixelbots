import ForgeWire

// A permission in the Mac's words (crates/forge/src/tui/view/ask/permission.rs
// and crates/forge/src/asks/cards.rs).

extension Ask.Target {
    /// What stands after "qa wants to".
    var wants: String {
        switch self {
        case .command: "run a command"
        case .file(let file): "\(inALine(file.op.text)) a file"
        case .card(let card): "create a card\(card.ready == nil ? "" : ", which starts work")"
        case .comment(let comment): "comment on card #\(comment.card)"
        case .move(let move): "move card #\(move.card)\(move.startsNothing ? "" : ", which starts work")"
        case .edit(let edit): "edit card #\(edit.card)"
        case .tool(let tool): "call the MCP tool \(AskPage.code(tool.tool))"
        case .other: "do something new"
        }
    }
}

extension AskPage {
    private static let asOwner = Fact("as", "you, on your Mac")
    private static let oneCall = Fact("covers", "this one call")

    /// A summary is safe only for this exact scope. A partial command,
    /// granted secrets or any future facts must be presented in full.
    public var simpleCommandScope: String? {
        guard case .command = box.first,
            facts.filter({ $0.name != "asked" }) == [Self.asOwner, Self.oneCall] else { return nil }
        return "Runs once as you on your Mac."
    }

    mutating func ask(_ permission: Ask.Permission, _ who: String) {
        answers = .signed("Allow once", "Deny")
        onlyOnMac =
            if case .command = permission.target {
                "Edit the command or save a rule on your Mac."
            } else {
                "Keeping a rule is done on your Mac."
            }
        let reason = permission.reason.map(flowing).flatMap {
            $0.isEmpty ? nil : Fact("reason", $0, .theirs)
        }
        switch permission.target {
        case .command(let command):
            box = [.command(command.line)]
            add(Fact("in", Self.code(command.cwd)), reason)
            facts = [Self.asOwner]
            if command.asking != [command.line], !command.asking.isEmpty {
                facts.append(Fact("asking", command.asking.map(Self.code).joined(separator: "\n")))
            }
            if let given = command.given, !given.isEmpty {
                let each = given.map {
                    "\($0.secrets.map(inALine).joined(separator: ", ")) to \(Self.code($0.command))"
                }
                facts.append(Fact("gives", each.joined(separator: "\n")))
            }
            facts.append(Self.oneCall)
        case .file(let file): ask(file, reason)
        case .card(let card):
            box = [.title(inALine(card.title))] + Self.words(card.description)
            add(
                Self.labels(card.labels), card.priority.map { Fact("priority", inALine($0.text)) },
                reason)
            let column = card.ready == nil ? "Backlog" : "Ready"
            facts = [Fact("in", "\(column) of the \(inALine(card.project)) board")]
            if let ready = card.ready {
                facts.append(Fact("for", inALine(ready.assignee)))
                if ready.starts != "a run of \(ready.assignee)" {
                    facts.append(Fact("starts", inALine(ready.starts)))
                }
            }
            facts.append(Fact("as", who))
            facts.append(Fact("covers", "this one card"))
        case .comment(let comment):
            box = Self.words(comment.text)
            add(reason)
            facts = [Fact("as", who), Fact("covers", "this one comment")]
        case .move(let move): ask(move, reason, who)
        case .edit(let edit): ask(edit, reason, who)
        case .tool(let tool):
            box = [.exact(arguments(tool.arguments))]
            add(reason)
            facts = [
                Fact("on", "\(inALine(tool.server)), as you connected it"),
                Fact("covers", "this one call"),
            ]
        case .other: add(reason)
        }
    }

    private mutating func ask(_ file: Ask.File, _ reason: Fact?) {
        box = [.exact(inALine(file.path))] + change(file.write?.diff ?? [])
        add(reason)
        facts = [Fact("in", "the project")]
        if let write = file.write { facts.append(Fact("write", write.words)) }
        let isWrite = file.op == .known(.write)
        // Of a change that isn't sent whole nothing here covers all.
        if (file.write?.more ?? 0) == 0 {
            facts.append(Fact("covers", "this one \(isWrite ? "write" : "call")"))
        }
        if isWrite, file.write == nil {
            warnings.append("Pixelbots can't show what it changes: read the file before you answer.")
        }
    }

    private mutating func ask(_ move: Ask.Move, _ reason: Fact?, _ who: String) {
        box = [.title(inALine(move.title))]
        // A card's title may be a bot's words, so these stand in the box.
        add(move.starts.map { Fact("starts", $0.whole(moved: move.card), .theirs) })
        // A yes starts the card as it is, so that's shown whole.
        if !move.startsNothing || move.to.actsAs == .known(.ready) {
            box += Self.words(move.description)
            add(
                Self.labels(move.labels), Fact("priority", inALine(move.priority.text)),
                Fact("for", Self.name(move.assignee)), reason)
        } else {
            add(reason)
        }
        if move.tainted == true, !move.startsNothing {
            warnings.append(
                "A run that read content from outside wrote on this card: what it starts counts as "
                    + "having read it too.")
        }
        facts = [
            Fact("from", "\(inALine(move.from.name)) to \(inALine(move.to.name))"),
            Fact("on", "the \(inALine(move.project)) board"),
        ]
        let starts = move.starts.map(\.who) + (move.setsOff ?? []).map(\.words)
        if !starts.isEmpty {
            facts.append(Fact("starts", starts.joined(separator: "\n")))
        } else if move.to.actsAs == .known(.ready) {
            facts.append(Fact("starts", "nothing: no bot is assigned to it"))
        }
        facts.append(Fact("as", who))
        facts.append(Fact("covers", "this one move"))
    }

    private mutating func ask(_ edit: Ask.Edit, _ reason: Fact?, _ who: String) {
        if edit.newTitle == nil { box = [.title(inALine(edit.title))] }
        let listed = { (all: [String]) in
            all.isEmpty ? "none" : all.map(inALine).joined(separator: ", ")
        }
        let changed = [
            edit.newTitle.map { ("title", inALine($0), inALine(edit.title)) },
            edit.labels.map { ("labels", listed($0.now), listed($0.was)) },
            edit.priority.map { ("priority", inALine($0.now.text), inALine($0.was.text)) },
            edit.assignee.map { ("for", Self.name($0.now), Self.name($0.was)) },
        ].compactMap(\.self)
        add(changed.map { Fact($0.0, "\($0.1)\nwas \($0.2)", .theirs) })
        box += change(edit.description?.diff ?? [])
        add(reason)
        facts = [Fact("on", "the \(inALine(edit.project)) board")]
        if let text = edit.description { facts.append(Fact("text", text.ofADescription)) }
        facts.append(Fact("as", who))
        facts.append(Fact("covers", "this one edit"))
    }

    // MARK: Its parts

    private mutating func add(_ facts: Fact?...) { add(facts.compactMap(\.self)) }

    private mutating func add(_ facts: [Fact]) {
        if !facts.isEmpty { box.append(.facts(facts)) }
    }

    private static func words(_ text: String?) -> [Part] {
        guard let text, !text.allSatisfy(\.isWhitespace) else { return [] }
        return [.words(marked(text, .many))]
    }

    private static func labels(_ labels: [String]?) -> Fact? {
        guard let labels, !labels.isEmpty else { return nil }
        return Fact("labels", labels.map(inALine).joined(separator: ", "), .theirs)
    }

    private static func name(_ actor: Actor?) -> String {
        switch actor {
        case .bot(let bot): inALine(bot)
        case .you: "you"
        case .forge: "Pixelbots"
        case .other(let word): inALine(word)
        case nil: "nobody"
        }
    }
}

extension Ask.Write {
    /// What it does to the text, in a few words.
    var words: String {
        let lines = { AskPage.count($0, "line") }
        if new { return empty ? "a new file, empty" : "a new file of \(lines(added))" }
        if empty { return "leaves it empty: takes away \(lines(removed))" }
        switch (added, removed) {
        case (0, 0): return "changes nothing"
        case (_, 0): return "adds \(lines(added))"
        case (0, _): return "takes away \(lines(removed))"
        default: return "adds \(lines(added)), takes away \(removed)"
        }
    }

    /// The same of a card's description, which is no file.
    var ofADescription: String {
        let lines = { AskPage.count($0, "line") }
        if empty { return "taken away: \(lines(removed))" }
        if new { return "a new one of \(lines(added))" }
        return "takes away \(lines(removed)), adds \(added)"
    }
}

extension Ask.Move {
    fileprivate var startsNothing: Bool { starts.isEmpty && (setsOff ?? []).isEmpty }
}

extension Ask.Start {
    /// `developer on #83`, or `workflow feature for developer on #83 once #85
    /// is done`.
    var words: String {
        let (bot, starts) = (inALine(bot), inALine(starts))
        return "\(starts == "a run of \(bot)" ? bot : "\(starts) for \(bot)") on #\(card)\(once)"
    }

    /// `developer on #83`: in Forge's words alone.
    fileprivate var who: String { "\(inALine(bot)) on #\(card)\(once)" }

    /// `workflow feature for developer once #61 is done, on #62 Export CSV`;
    /// of the card that's `moved` itself, without its name.
    fileprivate func whole(moved: Int) -> String {
        let (bot, starts) = (inALine(bot), inALine(starts))
        let what = starts == "a run of \(bot)" ? starts : "\(starts) for \(bot)"
        return "\(what)\(once)\(card == moved ? "" : ", on #\(card) \(inALine(title))")"
    }

    private var once: String {
        let after = (after ?? []).map { "#\($0)" }
        if after.isEmpty { return "" }
        return " once \(after.joined(separator: " and ")) \(after.count == 1 ? "is" : "are") done"
    }
}

extension Ask.SetsOff {
    var words: String { "\(inALine(starts)) by the routine \(AskPage.code(routine))" }
}

/// A call's arguments, one to a line: `to: "status@example.com"`. What isn't
/// the JSON object it should be stays as it came.
func arguments(_ json: String) -> String {
    let text = json.trimmingPrefix(while: \.isWhitespace)
    guard text.first == "{" else { return marked(json, .many) }
    var (parts, part, depth) = ([String](), "", 0)
    var (isText, isEscaped) = (false, false)
    for character in text {
        var isSyntax = false
        if isText {
            isText = character != "\"" || isEscaped
            isEscaped = character == "\\" && !isEscaped
        } else {
            switch character {
            case "\"": isText = true
            case "{", "[":
                depth += 1
                isSyntax = depth == 1
            case "}", "]":
                depth -= 1
                isSyntax = depth == 0
            case "," where depth == 1:
                parts.append(part)
                (part, isSyntax) = ("", true)
            default: break
            }
        }
        if !isSyntax { part.append(character) }
    }
    guard depth == 0, !isText else { return marked(json, .many) }
    if !part.allSatisfy(\.isWhitespace) { parts.append(part) }
    return parts.map { part in
        let part = part.drop(while: \.isWhitespace)
        // The name's own quotes go, as it's a name and not a value.
        guard let colon = part.dropFirst().range(of: "\":")?.lowerBound, part.first == "\"" else {
            return inALine(String(part))
        }
        let value = part[part.index(colon, offsetBy: 2)...].drop(while: \.isWhitespace)
        return inALine("\(part[part.index(after: part.startIndex)..<colon]): \(value)")
    }.joined(separator: "\n")
}
