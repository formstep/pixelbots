import ForgeWire

// Whether a card is done, and all that a yes does, in the Mac's words
// (crates/forge/src/asks/done.rs).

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

    /// What a yes does, a sentence each.
    fileprivate var does: [String] {
        let starts = starts.map(\.words) + (setsOff ?? []).map(\.words)
        return (branch.map(brings) ?? [])
            + (starts.isEmpty ? [] : ["starts \(starts.joined(separator: ", "))"])
    }

    private func brings(_ branch: Ask.Branch) -> [String] {
        let onto = inALine(branch.onto)
        // It changed nothing, so there's nothing to bring.
        if branch.files?.isEmpty == true { return [] }
        if branch.byPullRequest == true {
            return ["brings nothing into \(onto): that takes a pull request"]
        }
        guard let way = branch.comesIn else { return ["brings it into \(onto)"] }
        return ["brings it into \(onto)\(way.terms)", way.yoursWords].compactMap(\.self)
    }
}

extension Ask.Branch.ComesIn {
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
    /// How many files are named; a line says how many more there are.
    private static let mostFiles = 5

    mutating func ask(_ done: Ask.Done, _ who: String) {
        if done.tainted == true { warnings.append("\(who) had read content from outside") }
        if let changed = done.changed {
            let what =
                switch changed {
                case .known(.commit): "The work on #\(done.card)"
                case .known(.starts): "What it starts"
                case .known(.card), .other: "#\(done.card)"
                }
            warnings.append("\(what) has changed since you answered. This is how it is now.")
        }
        if let said = done.said, !said.text.allSatisfy(\.isWhitespace) {
            box = [.words(marked(said.text, .many))]
        }
        facts = [Fact("changed", Self.files(of: done))]
        let does = done.does
        if !does.isEmpty { facts.append(Fact("done", does.joined(separator: "; "))) }
        if let stays = done.stays, !stays.isEmpty {
            let each = stays.map { "#\($0.card) stays in Ready: \(inALine($0.why))" }
            facts.append(Fact("then", each.joined(separator: "\n")))
        }
        // Without a bot that works on, nobody would get what you write.
        if done.worksOn != nil { answers = .notYet(card: done.card) }
        onMac = Self.saidOnMac(done)
    }

    private static func files(of done: Ask.Done) -> String {
        if let branch = done.branch, branch.files == nil { return "what changed can't be read" }
        // What the branch it goes back to changed too is what you'd look at.
        let onto = done.branch.map { " · \(inALine($0.onto)) changed it too" } ?? ""
        let files = done.branch?.files.map { files in
            (files.filter { $0.both == true } + files.filter { $0.both != true })
                .map { $0.file.words + ($0.both == true ? onto : "") }
        } ?? (done.edited ?? []).map(\.words)
        guard files.count > mostFiles else {
            return files.isEmpty ? "no files" : files.joined(separator: "\n")
        }
        return (files.prefix(mostFiles) + ["\(files.count - mostFiles) more on your Mac"])
            .joined(separator: "\n")
    }

    /// Why its yes is the Mac's: it brings the work in there.
    private static func saidOnMac(_ done: Ask.Done) -> OnMac {
        let branch = done.branch
        let onto = inALine(branch?.onto ?? "")
        if branch?.comesIn?.gone == true {
            return OnMac(head: answerThere, why: "\(onto) is gone, so there's nowhere to bring its work.")
        }
        if branch?.comesIn?.unlinked == true {
            return OnMac(head: answerThere, why: "Its folder isn't linked on your Mac any more.")
        }
        let why =
            if let files = branch?.comesIn?.inTheWay, !files.isEmpty {
                "Files of yours that aren't committed are in its way there."
            } else if branch == nil || branch?.byPullRequest == true || branch?.files?.isEmpty == true {
                "That moves the card to Done."
            } else if branch?.comesIn?.yours == .along {
                "That brings its changes into your files."
            } else {
                "That brings its changes into \(onto)."
            }
        return OnMac(head: done.didntComeIn ? "Try again on your Mac" : "Say it's done on your Mac", why: why)
    }
}
