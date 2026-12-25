import ForgeWire

/// What the day used of its tokens: `412k of 2M`.
public struct TokensToday: Hashable, Sendable {
    /// `412k of 2M`
    public var words: String
    /// `412 thousand of 2 million`, to be read aloud.
    public var aloud: String
    /// How much of the day's tokens is used, from 0 to 1.
    public var share: Double

    public init(_ usage: UsageSummary) {
        let (used, daily) = (usage.today.tokens, usage.dailyTokens)
        words = "\(shortCount(used)) of \(shortCount(daily))"
        aloud = "\(used == 0 ? "None" : spoken(used)) of \(spoken(daily))"
        share = daily > 0 ? min(1, Double(used) / Double(daily)) : 1
    }
}

extension UsageSummary.BotUse {
    /// `164k tokens in 3 runs`
    public var words: String {
        "\(shortCount(tokens)) tokens in \(runs) \(runs == 1 ? "run" : "runs")"
    }
}

/// A count in few digits, as the terminal says it: `96`, `2.4k`, `31k`,
/// `1.2M`.
func shortCount(_ count: Int) -> String {
    let (digits, unit) = short(count)
    return digits + unit.letter
}

private func spoken(_ count: Int) -> String {
    let (digits, unit) = short(count)
    return digits + unit.word
}

private func short(_ count: Int) -> (String, (letter: String, word: String)) {
    let (size, unit) =
        switch count {
        case ..<1_000: (1, ("", ""))
        case ..<1_000_000: (1_000, ("k", " thousand"))
        default: (1_000_000, ("M", " million"))
        }
    let (whole, tenth) = (count / size, count % size * 10 / size)
    return (size > 1 && whole < 10 && tenth > 0 ? "\(whole).\(tenth)" : "\(whole)", unit)
}
