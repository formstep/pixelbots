import ForgeWire

// Whether a card is done, and all that a yes does, in the Mac's words
// (crates/forge/src/asks/done.rs, and of why its work didn't come in
// crates/forge/src/arrivals.rs).

extension Ask.Done {
    /// `reviewer finished #80. Is it done?`
    var words: String {
        if didntComeIn { return "#\(card) didn't come in, twice in a row. Try again?" }
        if let workflow { return "#\(card) has gone through \(inALine(workflow)). Is it done?" }
        guard let bot = said?.bot else { return "#\(card) is finished. Is it done?" }
        return "\(inALine(bot)) finished #\(card). Is it done?"
    }

    /// Whether its work didn't come in, twice in a row.
    public var didntComeIn: Bool { missed?.again == true }

    /// Whether the Mac offers a yes: there's somewhere to bring its work, or
    /// nothing to bring.
    public var takesYes: Bool { brought?.comesIn?.hasPlace ?? true }

    /// The branch whose work a yes brings in.
    fileprivate var brought: Ask.Branch? {
        branch.flatMap { $0.bringsSomething && $0.byPullRequest != true ? $0 : nil }
    }

    /// What a yes does, a sentence each. Nothing where there's no yes.
    fileprivate var does: [String] {
        guard takesYes else { return [] }
        let starts = starts.map(\.words) + (setsOff ?? []).map(\.words)
        return (branch.map(brings) ?? [])
            + (starts.isEmpty ? [] : ["starts \(starts.joined(separator: ", "))"])
    }

    private func brings(_ branch: Ask.Branch) -> [String] {
        guard branch.bringsSomething else { return [] }
        let onto = inALine(branch.onto)
        if branch.byPullRequest == true {
            return [
                "brings nothing into \(onto): that takes a pull request",
                "Pixelbots doesn't open one yet: \(AskPage.code(branch.name)) stays for you",
            ]
        }
        guard let way = branch.comesIn else { return ["brings it into \(onto)"] }
        return ["brings it into \(onto)\(way.terms)", way.yoursWords].compactMap(\.self)
    }

    /// Why you're asked again, if what's new since your yes doesn't say it.
    fileprivate var changedWords: String? {
        guard let changed else { return nil }
        let what: String
        switch changed {
        case .known(.commit):
            if hasNew { return nil }
            what = "The work on #\(card)"
        case .known(.starts): what = "What it starts"
        case .known(.card), .other: what = "#\(card)"
        }
        return "\(what) has changed since. This is how it is now."
    }

    /// Whether it's known which files are other than when you said yes.
    fileprivate var hasNew: Bool { agreedAtMs != nil && branch?.new?.isEmpty == false }

    /// That it didn't come in and why, a warning each.
    fileprivate func missedWords(_ moment: Moment) -> [String] {
        guard let missed else { return [] }
        let untouched = missed.why.hasMovedYours ? "" : " Nothing of yours has changed."
        let toDo = missed.why.toDo.map { " \($0)" } ?? ""
        let why = missed.why.words(onto: AskPage.code(missed.onto))
        // The head says twice in a row itself.
        if didntComeIn { return why.map { ["\($0) again.\(untouched)\(toDo)"] } ?? [] }
        let when = "It didn't come in \(moment.said(missed.atMs)).\(untouched)"
        // Of these it's said how it is now.
        switch missed.why {
        case .inTheWay, .gone, .unlinked: return [when]
        case .conflicts, .check, .trouble, .other:
            return [when] + (why.map { ["\($0).\(toDo)"] } ?? [])
        }
    }
}

extension Ask.Done.Why {
    /// As a sentence without its end.
    fileprivate func words(onto: String) -> String? {
        switch self {
        case .conflicts: "It conflicts with \(onto)"
        case .check(let check):
            check.ranOutMs.map { "\(AskPage.code(check.command)) took longer than \(limit($0))" }
                ?? "\(AskPage.code(check.command)) failed"
        case .inTheWay: "Changes of yours are in the way"
        case .gone: "The branch \(onto) is gone"
        case .unlinked: "Its folder isn't linked any more"
        case .trouble(let trouble): String(inALine(trouble.said).trimmingSuffix { $0 == "." })
        case .other: nil
        }
    }

    fileprivate var toDo: String? {
        if case .trouble(let trouble) = self { trouble.toDo.map(inALine) } else { nil }
    }

    fileprivate var hasMovedYours: Bool {
        switch self {
        case .trouble(let trouble): trouble.moved == true
        // What the app doesn't know it doesn't promise.
        case .other: true
        case .conflicts, .check, .inTheWay, .gone, .unlinked: false
        }
    }

    /// What isn't Forge's: the files in conflict, or a program's words.
    fileprivate var beside: Fact? {
        switch self {
        case .conflicts(let files) where !files.isEmpty:
            return Fact("conflicts", files.map(AskPage.code).joined(separator: "\n"))
        case .check(let check): return Self.printed(check.printed)
        case .trouble(let trouble): return trouble.printed.flatMap(Self.printed)
        case .conflicts, .inTheWay, .gone, .unlinked, .other: return nil
        }
    }

    private static func printed(_ text: String) -> Fact? {
        let text = text.trimmingSuffix(while: \.isWhitespace)
        return text.isEmpty ? nil : Fact("printed", marked(String(text), .many), .printed)
    }
}

/// A limit in the biggest unit that says it whole: `30 minutes`.
private func limit(_ ms: Int) -> String {
    switch ms / 1_000 {
    case let seconds where seconds >= 3_600 && seconds.isMultiple(of: 3_600):
        AskPage.count(seconds / 3_600, "hour")
    case let seconds where seconds >= 60 && seconds.isMultiple(of: 60):
        AskPage.count(seconds / 60, "minute")
    case let seconds: AskPage.count(seconds, "second")
    }
}

extension StringProtocol {
    fileprivate func trimmingSuffix(while isLeftOut: (Character) -> Bool) -> SubSequence {
        self[..<(lastIndex { !isLeftOut($0) }.map(index(after:)) ?? startIndex)]
    }
}

extension Ask.Branch {
    /// Whether it has changes to bring in, as far as that's known.
    fileprivate var bringsSomething: Bool {
        !(files?.isEmpty ?? changed.map { $0.files == 0 } ?? false)
    }

    /// `main has moved on by 4 commits. They're merged with it first.`
    fileprivate var aheadWords: String? {
        guard let ahead = comesIn?.ahead, ahead > 0 else { return nil }
        let moved = "\(AskPage.code(onto)) has moved on by \(AskPage.count(ahead, "commit"))"
        return moved + (ahead == 1 ? ", which is merged with it first." : ". They're merged with it first.")
    }
}

extension Ask.Branch.ComesIn {
    fileprivate var hasPlace: Bool { gone != true && unlinked != true }

    /// What's in the way of it, or that there's nowhere to bring it.
    fileprivate func obstacle(onto: String) -> String? {
        if unlinked == true {
            return "The folder \(AskPage.code(folder)) isn't linked any more, so there's nowhere to "
                + "bring it."
        }
        if gone == true {
            return "The branch \(AskPage.code(onto)) is gone, so there's nowhere to bring it."
        }
        guard let files = inTheWay, let last = files.last else { return nil }
        let first = files.dropLast().map(AskPage.code).joined(separator: ", ")
        let named = first.isEmpty ? AskPage.code(last) : "\(first) and \(AskPage.code(last))"
        return "\(named) \(files.count == 1 ? "has" : "have") changes of yours that aren't "
            + "committed. Until you commit or stash them, a yes brings nothing in."
    }

    /// After which card, and on what condition.
    fileprivate var terms: String {
        let after = after.map { " after #\($0)" } ?? ""
        let checks = checks ?? []
        if checks.isEmpty { return "\(after), not tested" }
        let passes = checks.count == 1 ? "passes" : "pass"
        return "\(after)\(after.isEmpty ? "" : ",") if "
            + "\(checks.map(AskPage.code).joined(separator: " and ")) \(passes)"
    }

    /// What becomes of the files in your checkout.
    fileprivate var yoursWords: String? {
        let folder = AskPage.code(folder)
        return switch yours {
        case .along: "your files in \(folder) change with it"
        case .onBranch(let branch): "\(folder) is on \(inALine(branch)): your files stay as they are"
        case .onNone: "\(folder) is on no branch: your files stay as they are"
        case .behind: "your files in \(folder) stay as they are"
        case .other: nil
        }
    }
}

extension Ask.Done.Edited {
    /// `src/refund.rs +84 −3`.
    fileprivate var words: String {
        let lines = lines.map { "+\($0.added) −\($0.removed)" }
        return [AskPage.code(path), lines, deleted == true ? "deleted" : nil]
            .compactMap(\.self).joined(separator: " ")
    }
}

extension AskPage {
    mutating func ask(_ done: Ask.Done, _ who: String, _ moment: Moment, onPhone: Bool) {
        let branch = done.branch
        warnings =
            done.missedWords(moment)
            + [
                done.changedWords,
                done.tainted == true ? "\(who) had read content from outside" : nil,
                branch.flatMap { $0.comesIn?.obstacle(onto: $0.onto) },
            ].compactMap(\.self)
        if let said = done.said, !said.text.allSatisfy(\.isWhitespace) {
            box = [.words(marked(said.text, .many))]
        }
        if let beside = done.missed?.why.beside { box.append(.facts([beside])) }

        facts = Self.files(of: done)
        let does = done.does
        if !does.isEmpty {
            facts.append(Fact(done.didntComeIn ? "try again" : "done", does.joined(separator: "; ")))
        }

        if let at = done.agreedAtMs, done.hasNew {
            notes.append("You said yes \(moment.said(at)). What's new since then stands first.")
        }
        if let ahead = branch?.aheadWords { notes.append(ahead) }
        // Without a bot that works on, nobody would get what you write.
        if let bot = done.worksOn {
            answers = .notYet(card: done.card)
            let what = done.didntComeIn ? "Say what to do" : "Say what's missing"
            under.append("\(what), and \(inALine(bot)) works on.")
        }
        guard done.takesYes else {
            under.append("It takes no yes until there's a place to bring it.")
            return
        }
        notes += (done.stays ?? []).map { "#\($0.card) stays in Ready: \(inALine($0.why))" }
        if onPhone, !done.didntComeIn {
            // Establish the phone's supported signed answer here, before
            // holdsMore/leftOut and Way apply their canonical refusals.
            // A view must never erase those refusals to offer a Done yes.
            answers = .signed("Yes, done", "Not yet")
            return
        }
        let along = done.brought?.comesIn.map { $0.yours == .along && ($0.inTheWay ?? []).isEmpty }
        onMac = OnMac(
            head: done.didntComeIn ? Self.answerThere : "Say it's done on your Mac",
            why: along == true ? "That brings its changes into your files." : nil)
    }

    /// Every file its work changed, those that are new since your yes first.
    private static func files(of done: Ask.Done) -> [Fact] {
        let named = { (files: [String]) in
            files.isEmpty ? "no files" : files.joined(separator: "\n")
        }
        guard let branch = done.branch else {
            return [Fact("changed", named((done.edited ?? []).map(\.words)))]
        }
        let new = branch.new ?? []
        let facts = new.isEmpty ? [] : [Fact("new", named(new.map(\.words)))]
        guard let files = branch.files else {
            return facts + [Fact("changed", "what changed can't be read")]
        }
        // What the branch it goes back to changed too is what you'd look at.
        let both = files.filter { $0.both == true }.map {
            "\($0.file.words) · \(inALine(branch.onto)) changed it too"
        }
        return facts + [
            Fact("changed", named(both + files.filter { $0.both != true }.map(\.file.words)))
        ]
    }
}
