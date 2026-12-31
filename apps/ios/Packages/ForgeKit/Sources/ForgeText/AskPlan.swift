import ForgeWire

// A project a bot proposes and a change to one, in the Mac's words
// (crates/forge/src/asks/plan.rs). What a yes does is said from what Forge
// worked out, never from what the bot wrote.

extension Ask.Plan {
    /// Over a plan whose bot had read something from outside.
    fileprivate var warning: String? {
        guard tainted else { return nil }
        let comes =
            setsOff.isEmpty
            ? "nothing starts, and its cards go to Backlog, marked."
            : "its cards go to Backlog, marked, and what a routine starts on one counts as having "
                + "read it too."
        return "\(inALine(by)) had read something from outside: \(comes)"
    }

    /// What a yes starts, each a line: `developer on cards 1 and 2`, and
    /// ``triage by the routine `sort-new` on card 4``.
    var starting: [String] {
        // Who works, with the numbers of its cards, in the plan's order.
        var each: [(who: String, cards: [Int])] = []
        for (at, card) in cards.enumerated() where card.then != .known(.waits) && card.then != .known(.backlog) {
            let bot = inALine(card.bot)
            let work = inALine(card.work)
            let who = work == "a run of \(bot)" ? bot : work
            if let known = each.firstIndex(where: { $0.who == who }) {
                each[known].cards.append(at + 1)
            } else {
                each.append((who, [at + 1]))
            }
        }
        return each.map { "\($0.who) \(on($0.cards))" }
            + setsOff.map { set in
                let every = set.cards.count > 1 && set.cards.count == cards.count
                return "\(inALine(set.starts)) by the routine \(AskPage.code(set.routine)) "
                    + (every ? "on every card" : on(set.cards))
            }
    }

    private func on(_ cards: [Int]) -> String {
        "on \(cards.count == 1 ? "card" : "cards") \(all(cards.map(String.init)))"
    }

    private func all(_ names: [String]) -> String {
        guard let last = names.last, names.count > 1 else { return names.first ?? "" }
        return "\(names.dropLast().joined(separator: ", ")) and \(last)"
    }

    /// `1 · developer`, `3 · developer after 1 and 2`, and what comes of it.
    fileprivate func name(of card: Card, _ number: Int) -> String {
        let after = card.after.isEmpty ? "" : " after \(all(card.after.map(String.init)))"
        let then =
            switch card.then {
            case .known(.starts): "starts"
            case .known(.waits): "waits"
            case .known(.backlog): "Backlog"
            case .other(let word): inALine(word)
            }
        let work = inALine(card.work)
        let how = work.isEmpty || work == "a run of \(inALine(card.bot))" ? "" : ", \(work)"
        return "\(number) · \(inALine(card.bot))\(after) · \(then)\(how)"
    }
}

extension AskPage {
    static func head(_ plan: Ask.Plan) -> String {
        "\(inALine(plan.by)) proposes the project \(inALine(plan.project))"
    }

    static func head(_ change: Ask.ProjectChange) -> String {
        "\(inALine(change.by)) proposes a change to the project \(inALine(change.project))"
    }

    mutating func ask(_ plan: Ask.Plan) {
        onMac = OnMac(head: Self.answerThere, why: "A yes makes the project and starts its bots.")
        bot = plan.by
        warnings = [plan.warning, plan.stale.map(inALine)].compactMap(\.self)
        box = [.words(marked(plan.instructions, .many))]
        for (at, card) in plan.cards.enumerated() {
            let hasText = !card.text.allSatisfy(\.isWhitespace)
            box.append(
                .planned(
                    plan.name(of: card, at + 1), title: inALine(card.title),
                    text: hasText ? marked(card.text, .many) : nil))
        }
        let folder = plan.folder.map(inALine)
        let place = plan.path.map(Self.code).map { path in folder.map { "\($0), \(path)" } ?? path }
        let starting = plan.starting
        facts = [
            Fact("bots", plan.bots.isEmpty ? "none" : plan.bots.map(inALine).joined(separator: ", ")),
            Fact("in", place ?? folder ?? "no folder: its bots work without files"),
            Fact("starts", starting.isEmpty ? "nothing" : starting.joined(separator: "\n")),
        ]
    }

    mutating func ask(_ change: Ask.ProjectChange) {
        onMac = OnMac(head: Self.answerThere, why: "It holds for every run of its bots from now on.")
        bot = change.by
        warnings = [
            change.tainted
                ? "\(inALine(change.by)) had read something from outside: every bot in the project "
                    + "is told what it wrote." : nil,
            change.stale.map(inALine),
        ].compactMap(\.self)
        box = self.change(change.instructions ?? [])
        if let bots = change.bots {
            let listed = { (all: [String]) in
                all.isEmpty ? "none" : all.map(inALine).joined(separator: ", ")
            }
            facts = [Fact("bots", "\(listed(bots.now))\nwere \(listed(bots.was))")]
        }
    }
}
