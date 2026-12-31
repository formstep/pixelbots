/// A count in few digits, as the terminal says it: `96`, `2.4k`, `31k`,
/// `1.2M`.
func shortCount(_ count: Int) -> String {
    let (digits, unit) = short(count)
    return digits + unit.letter
}

/// The same to be read aloud: `412 thousand`.
func countAloud(_ count: Int) -> String {
    let (digits, unit) = short(count)
    return digits + unit.word
}

private func short(_ count: Int) -> (String, (letter: String, word: String)) {
    let (size, unit) =
        switch count {
        case ..<1_000: (1, ("", ""))
        case ..<1_000_000: (1_000, ("k", " thousand"))
        case ..<1_000_000_000: (1_000_000, ("M", " million"))
        default: (1_000_000_000, ("B", " billion"))
        }
    let (whole, tenth) = (count / size, count % size * 10 / size)
    return (size > 1 && whole < 10 && tenth > 0 ? "\(whole).\(tenth)" : "\(whole)", unit)
}
