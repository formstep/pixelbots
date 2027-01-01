import ForgeWire

/// An ask as it's shown whole, part by part and in this order
/// (docs/spec-ios.md §6). In its words what a machine reads stands between
/// backticks, as forged writes it.
public struct AskPage: Hashable, Sendable {
    /// Something in the box, which holds everything that isn't Forge's.
    public enum Part: Hashable, Sendable {
        /// As the bot wrote it: what hides in it is marked as it's drawn.
        case command(String)
        /// A file's path, or a call's arguments.
        case exact(String)
        /// A card's title.
        case title(String)
        /// A bot's.
        case words(String)
        case change([DiffLine])
        case facts([Fact])
        /// A card a bot plans: Forge's words for whose it is and what comes of
        /// it, then the bot's.
        case planned(String, title: String, text: String?)
    }

    public enum Answers: Hashable, Sendable {
        /// Yes and no, each signed.
        case signed(String, String)
        /// A question's, and your own words.
        case choices([String])
        /// A finished card's no: it opens the card, whose bot works on with
        /// what you write there.
        case notYet(card: Int)
        /// The place it was written in.
        case mention(in: String)
    }

    /// What's answered on the Mac only, and why if that isn't said already.
    public struct OnMac: Hashable, Sendable {
        public var head: String
        public var why: String?
    }

    /// The bot whose face stands at its head. None for Forge's own.
    public var bot: String?
    public var head: String
    /// Where it belongs: `shop · #85 Check the file in Excel`.
    public var place: String?
    public var warnings: [String] = []
    public var box: [Part] = []
    public var facts: [Fact] = []
    /// What the Mac says of why it matters.
    public var notes: [String] = []
    public var answers: Answers?
    /// What stands right under them: what comes of a no.
    public var under: [String] = []
    public var onMac: OnMac?

    /// What the Mac can do that a phone's answer can't.
    var onlyOnMac: String?
    /// Whether forged sent what a signed answer is signed for.
    var isWhole = false

    /// Which answers can be given from here (docs/spec-ios.md §6.3).
    public enum Way: Hashable, Sendable {
        /// This version of the app gives none.
        case notYet
        case all
        /// Not the signed ones: that Mac takes them on the Mac only.
        case off(mac: String)
        /// Not the signed ones: this phone was paired without a key for them.
        case noKey
        /// Not the signed ones: the key was there, and is gone.
        case keyGone
    }

    /// Local routing is not a substitute for the material being approved.
    /// The phone keeps its Mac-only guidance; this Mac says what is missing.
    public func onThisMac(_ info: ApprovalInfo) -> AskPage {
        var page = self
        page.onMac = nil
        page.notes.removeAll { $0 == Self.leftOut(info.ask.leftOut) }
        if let why = info.approvalRefusal { page.notes.append(why) }
        return page
    }

    /// What stands under answers that this version of the app can't give.
    public static let cantYet = "Answer this on your Mac. This version of the app can't yet."
    static let connect = "Connect to answer."

    /// Whether its answers are drawn and can't be given. "Not yet" is a
    /// message, which every way takes.
    public func isOff(_ way: Way) -> Bool {
        switch answers {
        case .signed, .choices, .mention: way == .notYet
        case .notYet, nil: false
        }
    }

    /// What stands under its answers, with why they're off.
    public func under(_ way: Way, isAway: Bool = false) -> [String] {
        guard isOff(way) else {
            return under + (isAway && answers != nil ? [Self.connect] : [])
        }
        return under + [Self.cantYet]
    }

    /// The page as it's answered from here: where a signed answer can't be
    /// given, it says why instead of offering it.
    public func on(_ way: Way) -> AskPage {
        guard case .signed = answers, way != .notYet else { return self }
        let why: String? =
            switch way {
            case .off(let mac): "Allowing from a phone is off on \(inALine(mac))."
            case .noKey: "This phone has no Face ID, so it can't answer this."
            case .keyGone:
                "Face ID changed since this phone was paired. Pair it again to answer from here."
            case .all, .notYet:
                isWhole ? nil : "This text goes on. Your Mac says more about it."
            }
        var page = self
        if let why {
            (page.answers, page.under) = (nil, [])
            page.onMac = OnMac(head: Self.answerThere, why: why)
        } else {
            page.under += [onlyOnMac].compactMap(\.self)
        }
        return page
    }
}

/// One of the Mac's names, and what stands beside it.
public struct Fact: Hashable, Sendable {
    /// Whose words it holds, which is how they're drawn.
    public enum Whose: Hashable, Sendable {
        /// Forge's: what a machine reads stands between backticks.
        case forges
        /// A bot's or a server's, so a backtick in it is one it wrote.
        case theirs
        /// What a program printed, line by line.
        case printed
    }

    public var name: String
    public var value: String
    public var whose: Whose

    public init(_ name: String, _ value: String, _ whose: Whose = .forges) {
        (self.name, self.value, self.whose) = (name, value, whose)
    }
}

/// Where an ask belongs, as far as this phone knows.
public struct AskPlace: Hashable, Sendable {
    public var card: Int?
    public var title: String?
    public var project: String?
    /// What its chat is called, where it's on no card.
    public var chat: String?

    public init(card: Int? = nil, title: String? = nil, project: String? = nil, chat: String? = nil) {
        (self.card, self.title, self.project, self.chat) = (card, title, project, chat)
    }

    /// `sayingNumber` is false under a head that has the card's number.
    func words(sayingNumber: Bool = true) -> String? {
        let number = card.flatMap { sayingNumber || title == nil ? "#\($0)" : nil }
        let named = [number, title.map(inALine)].compactMap(\.self).joined(separator: " ")
        if named.isEmpty { return chat.map { $0.prefix(1).uppercased() + $0.dropFirst() } }
        return [project.map(inALine), named].compactMap(\.self).joined(separator: " · ")
    }
}

extension AskPage {
    public init(
        _ info: ApprovalInfo, _ place: AskPlace, _ leader: Leader, _ moment: Moment,
        doneOnPhone: Bool = false
    ) {
        let asked = Fact("asked", moment.when(info.createdAtMs))
        let who = Self.name(info.requestedBy)
        bot = info.requestedBy == Self.forge ? nil : info.requestedBy
        head = Self.head(info, leader)
        isWhole = info.shown != nil
        self.place = place.words()
        switch info.ask {
        case .permission(let permission): ask(permission, who)
        case .budget(let budget):
            notes = ["A yes lets \(who) go on with \(inALine(budget.more))."]
            answers = .signed("Go on with \(inALine(budget.more))", "Stop the run")
        case .gate(let gate):
            bot = nil
            if let card = gate.card, card != place.card {
                self.place = AskPlace(card: card, project: place.project).words()
            }
            facts = [Fact("covers", "this gate")]
            answers = .signed("Pass it", "Stop it there")
            under = ["Stopped there, it waits for you, and resuming it asks again."]
        case .runStart(let start): ask(start, leader)
        case .question(let question):
            if question.tainted == true {
                warnings = ["This run has read content from outside. Don't answer with a secret."]
            }
            box = [.words(marked(question.question, .many))]
            let holds = place.card.map { "#\($0)" }
                ?? info.run.map { "\(who)'s run #\($0)" } ?? "its run"
            facts = [Fact("holds", "\(holds), until you answer")]
            answers = .choices(question.choices.map(inALine))
        case .mention(let mention):
            self.place = nil
            bot = mention.bot
            if mention.tainted == true {
                warnings = ["\(inALine(mention.bot)) had read content from outside"]
            }
            box = [.words(marked(mention.text, .many))]
            answers = .mention(in: leader.chat(mention.channel))
        case .done(let done):
            bot = done.said?.bot ?? bot
            self.place = AskPlace(
                card: done.card, title: done.title, project: place.project
            ).words(sayingNumber: false)
            ask(done, who, moment, onPhone: doneOnPhone)
        case .trust(let trust): ask(trust)
        case .proposal(let proposal): ask(proposal)
        case .text(let text): ask(text)
        case .mcpTools(let asked): ask(asked)
        case .plan(let plan): ask(plan)
        case .projectChange(let change): ask(change)
        case .newBot(let asked): ask(asked)
        case .botChange(let change): ask(change)
        case .readCode(let asked): ask(asked)
        case .other:
            self.place = "\(who) · \(asked.value)"
            onMac = OnMac(
                head: Self.answerThere, why: "This version of the app can't show it. Updating the app may.")
            return
        }
        facts.append(asked)
        let leftOut = info.ask.leftOut
        if info.holdsMore {
            // Nothing else wins over it: no answer covers what isn't shown.
            (answers, under) = (nil, [])
            onMac = OnMac(
                head: Self.answerThere,
                why: "This version of the app can't show all of it. Updating the app may.")
        } else if leftOut > 0, onMac == nil {
            answers = nil
            onMac = OnMac(head: Self.leftOut(leftOut), why: "Your Mac shows the whole change.")
            return
        }
        if leftOut > 0 { notes.insert(Self.leftOut(leftOut), at: 0) }
    }

    // MARK: The head

    static let forge = "forge"
    static let answerThere = "Answer this on your Mac"

    static func name(_ bot: String) -> String { bot == forge ? "Pixelbots" : inALine(bot) }

    /// Forge's sentence for what's asked. A bot's own words are never in it,
    /// but for the few it says its question is about.
    static func head(_ info: ApprovalInfo, _ leader: Leader) -> String {
        let who = name(info.requestedBy)
        switch info.ask {
        case .permission(let permission): return "\(who) wants to \(permission.target.wants)"
        case .budget(let budget):
            let run = info.run.map { " · run #\($0)" } ?? ""
            return "\(who) reached \(inALine(budget.reached))\(run)"
        case .gate(let gate):
            let commit = gate.commit.map { ", its branch at \(code(String($0.prefix(7))))" } ?? ""
            return "workflow \(code(gate.workflow)) #\(gate.run) waits for your OK at "
                + "\(code(gate.step))\(commit)"
        case .runStart(let start):
            return "\(inALine(start.by)) asks \(inALine(start.bot)) for work "
                + leader.at(start.channel)
        case .question(let question): return "\(who) asks \(inALine(question.about))"
        case .mention(let mention):
            return "\(inALine(mention.bot)) mentioned you \(leader.at(mention.channel))"
        case .done(let done): return done.words
        case .trust(let trust):
            let path = code(trust.path)
            return switch trust.change {
            case .known(.new): "\(path) appeared outside Pixelbots"
            case .known(.deleted): "\(path) was deleted outside Pixelbots"
            case .known(.changed), .other: "\(path) changed outside Pixelbots"
            }
        case .proposal(let proposal): return "\(inALine(proposal.bot)) proposes a rule for the team"
        case .text(let text):
            let name = inALine(text.name)
            let what =
                switch text.kind {
                case .skillChange: "a change to the skill \(name)"
                case .brief: "the brief \(name)"
                case .term:
                    "the glossary term \(code(text.name))"
                        + (text.avoid.isEmpty
                            ? "" : ", avoiding \(text.avoid.map(code).joined(separator: ", "))")
                case .decision: "the decision \(name)"
                }
            return "\(inALine(text.bot)) proposes \(what)"
        case .mcpTools(let asked):
            return asked.known
                ? "MCP server \(inALine(asked.server)) has new or changed tools"
                : "MCP server \(inALine(asked.server)) waits for your OK"
        case .plan(let plan): return head(plan)
        case .projectChange(let change): return head(change)
        case .newBot(let asked): return "\(inALine(asked.by)) proposes a new bot"
        case .botChange(let change):
            return "\(inALine(change.by)) proposes new instructions for \(inALine(change.bot))"
        case .readCode(let asked): return "May \(inALine(asked.bot)) read your code?"
        case .other: return "Something new waits for you"
        }
    }

    /// Something a machine reads, in one line. A backtick in it would end it.
    static func code(_ text: String) -> String {
        "`\(inALine(text).replacing("`", with: "⟨U+0060⟩"))`"
    }

    static func count(_ count: Int, _ what: String) -> String {
        "\(count) \(what)\(count == 1 ? "" : "s")"
    }

    /// `12 more changed lines aren't shown here.`
    static func leftOut(_ more: Int) -> String {
        "\(more) more changed \(more == 1 ? "line isn't" : "lines aren't") shown here."
    }

    // MARK: The kinds with few parts

    private mutating func ask(_ start: Ask.RunStart, _ leader: Leader) {
        bot = start.by
        let (starts, by) = (inALine(start.bot), inALine(start.by))
        if start.tainted == true {
            warnings.append(
                "\(by) had read content from outside: \(starts) would count as having read it too")
        }
        if start.project == nil { warnings.append("Pixelbots can't read which project this is for.") }
        if let folder = start.folder, !folder.linked {
            warnings.append(
                "It can't start: the folder \(inALine(folder.name)) isn't linked on your Mac.")
        }
        box = [.words(marked(start.text, .many))]
        let on = start.model.map { " on \(inALine($0))" } ?? ""
        let project = start.project.map(inALine)
        let whichIsFor = project.map { ", for \($0)" } ?? ""
        facts = [Fact("starts", "\(starts)\(on) \(leader.at(start.channel))\(whichIsFor)")]
        if let project {
            let place = start.folder.map { folder in
                "\(folder.linked ? "your checkout of" : "the folder") \(inALine(folder.name))"
            }
            facts.append(Fact("in", place ?? "no folder: \(project) has none"))
        }
        facts.append(Fact("reads it", "as \(by)'s words, not yours"))
        answers = .signed("Start it", "Start nothing")
    }

    // MARK: What your bots may do, and what they go by

    static let neverHere = OnMac(
        head: answerThere, why: "What your bots may do is never decided from a phone.")

    private mutating func ask(_ trust: Ask.Trust) {
        onMac = Self.neverHere
        bot = nil
        box = change(trust.diff ?? [])
        if trust.stale == true {
            warnings = [
                "It changed again since you were asked: trusting it is refused, and Pixelbots asks "
                    + "about it as it is now."
            ]
        } else if box.isEmpty {
            warnings = ["Pixelbots can't show what changed: read the file before you answer."]
        }
        notes = ["It decides what bots may do; the change isn't in the factory's last commit."]
    }

    private mutating func ask(_ proposal: Ask.Proposal) {
        onMac = Self.neverHere
        box = proposal.rules.map { .exact("+ \(inALine($0)) = always") }
        facts = [Fact("file", Self.code(proposal.file))]
        notes = ["A yes keeps these rules for \(inALine(proposal.bot)) in \(Self.code(proposal.file))."]
    }

    private mutating func ask(_ asked: Ask.ReadCode) {
        onMac = Self.neverHere
        bot = nil
        place = inALine(asked.folder)
        notes = [
            "It changes nothing by it. What it reads goes to Claude, as what any bot reads does.",
            "A yes covers the code of later projects too. Without one, \(inALine(asked.bot)) asks before it reads any."
        ]
    }

    private mutating func ask(_ text: Ask.Text) {
        onMac = Self.neverHere
        if text.tainted { warnings = ["It's from a run that read content from outside"] }
        if text.stale { warnings.append(text.refusal) }
        box = change(text.diff) + [.facts([Fact("reason", flowing(text.reason), .theirs)])]
        facts = [Fact("file", Self.code(text.file))]
        notes = ["A yes writes this change to \(Self.code(text.file))."]
    }

    private mutating func ask(_ asked: Ask.McpTools) {
        onMac = Self.neverHere
        bot = nil
        box = [.exact(inALine(asked.reach))]
        // What Forge says of a tool is its row's name: between the server's
        // own words it could be the server's.
        let rows =
            asked.settings.map { Fact("entry", inALine($0), .theirs) }
            + asked.tools.map { tool in
                let takes = tool.arguments.map(inALine).joined(separator: ", ")
                return Fact(
                    tool.changed ? "changed" : "new",
                    "\(inALine(tool.name)) (\(takes)): \(flowing(tool.description))", .theirs)
            }
        if !rows.isEmpty { box.append(.facts(rows)) }
        for tool in asked.tools {
            if let schema = tool.schema, !schema.allSatisfy(\.isWhitespace) {
                box += [.title("\(inALine(tool.name)) · input schema"), .exact(schema)]
            }
        }
        if asked.isServerOnly {
            warnings = [
                "Its command line or address is the factory's; OK it only if you know it."
            ]
            notes = [
                "It's new, or its entry in mcp/servers.toml changed. Pixelbots starts it for bots only "
                    + "once you OK it, and then asks about its tools."
            ]
        } else {
            warnings = [
                "What each tool says it does is the server's, not yours or the factory's."
            ]
            notes = [
                "Bots are also given each tool's input schema, in the server's words.",
                "Bots are offered only these versions; each call is still ruled by their "
                    + "permissions.",
            ]
        }
    }

    func change(_ lines: [DiffLine]) -> [Part] {
        lines.isEmpty ? [] : [.change(lines)]
    }
}

extension Ask.Text {
    /// Why a yes to it is refused now.
    fileprivate var refusal: String {
        switch kind {
        case .skillChange:
            "The file changed since: accepting is refused. Reject it, and \(inALine(bot)) can "
                + "propose again from the file as it is."
        case .brief:
            "A file has its name now: accepting is refused, and Pixelbots won't write over it. "
                + "Reject it."
        case .term: "The glossary can't take its row now: accepting is refused. Reject it."
        case .decision:
            "A decision has its name now: accepting is refused, and Pixelbots won't make another. "
                + "Reject it."
        }
    }
}

extension ApprovalInfo {
    /// What stands in a chat where it arose, in a line: `qa asks to run
    /// cargo test`.
    public func notice(_ leader: Leader) -> String {
        if case .permission(let permission) = ask, case .command(let command) = permission.target {
            return "\(AskPage.name(requestedBy)) asks to run \(AskPage.code(command.line))"
        }
        return AskPage.head(self, leader)
    }
}

/// How many wait in another factory: `4 wait for you`.
public func waitForYou(_ count: Int) -> String {
    count == 1 ? "1 waits for you" : "\(count) wait for you"
}
