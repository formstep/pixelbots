import ForgeWire

/// A run on its own page: what it was for, and what it did.
public struct RunPage: Hashable, Sendable {
    public let title: String
    /// What it was asked, whole as `run.get` says it, unless that's the title.
    public let facts: [Fact]
    /// Why it failed, in Forge's own words.
    public let failure: String?
    /// That it has read content from outside, and from where.
    public let warning: String?
    /// Calls of tools, the newest first. That the model thought between two
    /// of them says nothing.
    public let steps: [Step]

    /// `listed` is the run as the list has it, which says a card's title.
    public init(_ detail: RunDetail, listed: RunSummary?, _ leader: Leader) {
        let run = detail.run
        var whole = run
        whole.cardTitle = run.cardTitle ?? listed?.cardTitle
        whole.asked = run.asked ?? listed?.asked
        switch Work(whole, leader) {
        case .card(let number, let title): self.title = title ?? "#\(number)"
        case .words(let words): self.title = words
        }
        var facts: [Fact] = []
        if let asked = whole.asked.map(flowing), !asked.isEmpty, asked != title {
            facts.append(Fact("asked", asked, .theirs))
        }
        if run.card == nil { facts.append(Fact("in", leader.chat(run.channel))) }
        if let routine = run.routine, run.card != nil {
            facts.append(Fact("started by", readable(routine)))
        }
        if let used = run.used { facts.append(Fact("used", used)) }
        self.facts = facts
        let error = run.status == .known(.failed) ? run.error.map(flowing) : nil
        failure = error.flatMap { $0.isEmpty ? nil : $0 }
        warning = run.outsideWarning
        steps = detail.steps.reversed().compactMap { step in
            guard step.kind == .known(.toolCall) else { return nil }
            return Step(
                tool: step.tool ?? "", summary: step.summary ?? "",
                isFailed: step.status == .known(.failed))
        }
    }
}

extension RunSummary {
    /// The run's own warning, independent of whether it wrote on its card.
    public var outsideWarning: String? {
        let sources = (taintSources ?? []).map(flowing)
        return sources.isEmpty
            ? nil : "It has read content from outside: \(sources.joined(separator: ", "))."
    }

    /// `18k tokens in, 2k out`. None before it used any.
    fileprivate var used: String? {
        guard let tokensIn, let tokensOut, tokensIn + tokensOut > 0 else { return nil }
        return "\(shortCount(tokensIn)) tokens in, \(shortCount(tokensOut)) out"
    }

    /// Whether it stopped on its way, and can go on from where it was.
    public var canGoOn: Bool {
        [.known(.interrupted), .known(.suspended)].contains(status)
            || [.known(.canGoOn), .known(.waitsForClaude)].contains(standing)
    }
}

/// A routine's or a file's name as words: `Nightly e2e` for `nightly-e2e`.
public func readable(_ name: String) -> String {
    let words = inALine(name).replacing("-", with: " ")
    return words.prefix(1).uppercased() + words.dropFirst()
}

extension RoutineInfo {
    /// What it does and when, for its page.
    public var facts: [Fact] {
        let who =
            switch action {
            case .bot(let bot): inALine(bot)
            case .workflow(let name): "the workflow \(inALine(name))"
            case .other(let word): inALine(word)
            }
        let place = project.map { ", in \(inALine($0))" } ?? ""
        let guards = (guards ?? []).map(inALine).joined(separator: ", ")
        return [
            when.map { Fact("when", inALine($0)) },
            Fact("starts", who + place),
            guards.isEmpty ? nil : Fact("at most", guards),
        ].compactMap(\.self)
    }
}

extension RoutineFire {
    /// What came of it, where it started nothing: `over its budget`.
    public var refusal: String? {
        switch outcome {
        case .known(.started): nil
        case .known(.refused): "refused"
        case .known(.overBudget): "over its budget"
        case .known(.tooDeep): "too deep"
        case .known(.factoryOverBudget): "the factory's budget is used"
        case .known(.noProject): "no project"
        case .other(let word): inALine(word)
        }
    }

    /// How what it started stands.
    public var standing: Standing? {
        guard let status = (run ?? workflowRun)?.status else { return nil }
        return switch status {
        case .known(.completed): .done
        case .known(.failed): .of(.known(.failed))
        case .known(.proposed): .of(.known(.queued))
        case .known(.rejected): .of(.known(.notStarted))
        case .known(.cancelled): .of(.known(.stopped))
        case .known(.interrupted): .of(.known(.interrupted))
        case .known(.suspended): .of(.known(.paused))
        case .known(.queued): .of(.known(.queued))
        case .known(.running): .of(.known(.working))
        case .known(.waiting): .of(.known(.asksYou))
        case .other(let word): .of(.other(word))
        }
    }
}
